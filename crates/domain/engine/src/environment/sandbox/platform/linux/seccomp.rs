//! The system-call filter a confined process runs under: it may not create a
//! unix-domain socket (Landlock does not mediate `connect` on a pathname
//! socket, so a database or container socket would otherwise be reachable
//! with the server's own identity), may not set up `io_uring` (whose
//! operations bypass the filter), and may not make a system call of another
//! architecture or ABI. Nor may it reach a kernel keyring (`keyctl`,
//! `add_key`, `request_key`), so no key the user's other processes keep
//! there opens anything for it, and a runtime inside seals its secrets with a
//! key held only in its own memory; nor may it read or write another
//! process's memory (`ptrace`, `process_vm_readv`, `process_vm_writev`), so
//! a tool cannot take that key from the runtime that started it; nor may it
//! take a descriptor out of another process (`pidfd_getfd`) or advise on
//! another process's memory (`process_madvise`). `pidfd_open` stays allowed
//! (the runtime's process library waits on its children through it); a pidfd
//! alone only signals, and signals are scoped to the Landlock domain. The
//! runtime also makes itself non-dumpable (`forbid_inspection`), so no tool
//! of the same user opens its `/proc/<pid>/mem` or `environ`. Everything
//! else is allowed. Refusals return `EPERM`-style errors rather than kill,
//! so a debugger or a keyring user fails visibly inside a session. A host-side
//! tool ([`Sockets::None`]) may create no socket at all. The program is built
//! in the launcher and installed in the child after `no_new_privs`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;

const LOAD_WORD: u16 = 0x20;
const JUMP_EQUAL: u16 = 0x15;
const JUMP_AT_LEAST: u16 = 0x35;
const RETURN: u16 = 0x06;

const NR_OFFSET: u32 = 0;
const ARCH_OFFSET: u32 = 4;
const FIRST_ARGUMENT_OFFSET: u32 = 16;

const ALLOW: u32 = 0x7fff_0000;
const KILL_PROCESS: u32 = 0x8000_0000;
const ERRNO: u32 = 0x0005_0000;

#[cfg(target_arch = "x86_64")]
const NATIVE_ARCH: Option<u32> = Some(0xc000_003e);
#[cfg(target_arch = "aarch64")]
const NATIVE_ARCH: Option<u32> = Some(0xc000_00b7);
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const NATIVE_ARCH: Option<u32> = None;

#[cfg(target_arch = "x86_64")]
const FOREIGN_ABI_BIT: Option<u32> = Some(0x4000_0000);
#[cfg(not(target_arch = "x86_64"))]
const FOREIGN_ABI_BIT: Option<u32> = None;

const fn statement(code: u16, k: u32) -> libc::sock_filter {
    libc::sock_filter {
        code,
        jt: 0,
        jf: 0,
        k,
    }
}

const fn jump(code: u16, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
    libc::sock_filter { code, jt, jf, k }
}

fn number(nr: libc::c_long) -> io::Result<u32> {
    u32::try_from(nr).map_err(io::Error::other)
}

fn errno(code: libc::c_int) -> io::Result<u32> {
    Ok(ERRNO | u32::try_from(code).map_err(io::Error::other)?)
}

const REFUSED: [libc::c_long; 9] = [
    libc::SYS_io_uring_setup,
    libc::SYS_keyctl,
    libc::SYS_add_key,
    libc::SYS_request_key,
    libc::SYS_ptrace,
    libc::SYS_process_vm_readv,
    libc::SYS_process_vm_writev,
    libc::SYS_pidfd_getfd,
    libc::SYS_process_madvise,
];

// Why: Which sockets a confined process may create.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sockets {
    NoUnix,
    None,
}

pub(super) const fn supported() -> bool {
    NATIVE_ARCH.is_some()
}

pub(super) fn program(sockets: Sockets) -> io::Result<Option<Vec<libc::sock_filter>>> {
    let Some(arch) = NATIVE_ARCH else {
        return Ok(None);
    };
    let refused = errno(libc::EACCES)?;
    let mut program = vec![
        statement(LOAD_WORD, ARCH_OFFSET),
        jump(JUMP_EQUAL, arch, 1, 0),
        statement(RETURN, KILL_PROCESS),
        statement(LOAD_WORD, NR_OFFSET),
    ];
    if let Some(bit) = FOREIGN_ABI_BIT {
        program.push(jump(JUMP_AT_LEAST, bit, 0, 1));
        program.push(statement(RETURN, KILL_PROCESS));
    }
    for refused_call in REFUSED {
        program.push(jump(JUMP_EQUAL, number(refused_call)?, 0, 1));
        program.push(statement(RETURN, refused));
    }
    if sockets == Sockets::None {
        program.extend([
            jump(JUMP_EQUAL, number(libc::SYS_socket)?, 0, 1),
            statement(RETURN, refused),
            statement(RETURN, ALLOW),
        ]);
        return Ok(Some(program));
    }
    program.extend([
        jump(JUMP_EQUAL, number(libc::SYS_socket)?, 0, 3),
        statement(LOAD_WORD, FIRST_ARGUMENT_OFFSET),
        jump(JUMP_EQUAL, number(libc::c_long::from(libc::AF_UNIX))?, 0, 1),
        statement(RETURN, refused),
        statement(RETURN, ALLOW),
    ]);
    Ok(Some(program))
}
