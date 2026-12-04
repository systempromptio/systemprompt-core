//! The `headless` entry of this binary: the harness's headless commands,
//! `remote` among them, run as the role the instance starts for a `Remote`
//! session.
//!
//! `systemprompt headless remote ...` refuses with exit 77 unless the process
//! was started confined. The secret store is this process's own: the token
//! the instance writes on standard input is never kept for a later process.
//! The role's host id, brand, project layout, members and their seeds are
//! the binary's own: the caller hands them in as a [`HeadlessRole`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{BufReader, stderr, stdin, stdout};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use systemprompt_device::secure::platform_sealer;
use systemprompt_engine::config::Layout;
use systemprompt_harness::command::{ExitStatus, HeadlessHost, MemorySettings, Streams, execute};
use systemprompt_harness::contract::{Dependencies, SpExtensionRegistration};
use systemprompt_harness::extension::HostInfo;
use systemprompt_identifiers::HostId;
use systemprompt_traits::CancellationToken;

pub const HEADLESS: &str = "headless";
const SEALER_APP: &str = "systemprompt-remote-role";

/// What the composing binary supplies to its headless role.
///
/// The host id it presents to the instance, its brand, the project layout, the
/// members it registers and the seeds those members require.
#[derive(Debug, Clone)]
pub struct HeadlessRole {
    pub host: HostId,
    pub info: HostInfo,
    pub layout: Layout,
    pub registrations: Vec<SpExtensionRegistration>,
    pub seeds: Dependencies,
}

fn host(role: HeadlessRole) -> HeadlessHost {
    let root = PathBuf::from(".");
    HeadlessHost {
        host: role.host,
        info: role.info,
        layout: role.layout,
        seeds: role.seeds,
        device_name: role.info.display_name.to_owned(),
        data_root: root.clone(),
        home: root,
        documents: None,
        sealer: platform_sealer(SEALER_APP),
        settings: Arc::new(MemorySettings::default()),
        registrations: role.registrations,
        verdicts_enabled: true,
        search_path: None,
        path_ext: None,
    }
}

// Why: reqwest 0.13 is built with `rustls-no-provider`; the role's clients
// panic unless a process-wide provider is installed before the first one.
// aws-lc-rs is the
// provider that offers the hybrid post-quantum group X25519MLKEM768.
fn install_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    if rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_err()
    {
        tracing::debug!("rustls crypto provider was installed concurrently");
    }
}

#[must_use]
pub fn headless(args: Vec<String>, role: HeadlessRole) -> ExitCode {
    install_crypto_provider();
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    else {
        return ExitStatus::Internal.into();
    };
    let host = host(role);
    let cancel = CancellationToken::new();
    let status = runtime.block_on(execute(
        &host,
        args,
        Streams {
            input: BufReader::new(stdin()),
            output: stdout(),
            errors: stderr(),
        },
        &cancel,
    ));
    status.into()
}
