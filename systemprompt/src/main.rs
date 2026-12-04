//! The `systemprompt` binary: the CLI over `reference()`, the kernel and every
//! capability this build enables, and the `headless` entry the `Remote`
//! runtime starts this same binary as, with the reference headless role.
//!
//! The capability crates are linked through this crate's library, which
//! re-exports each of them, so their link-time registrations are present.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::process::ExitCode;

fn main() -> Result<ExitCode, systemprompt::RunError> {
    #[cfg(feature = "remote-runtime")]
    {
        let mut args = std::env::args().skip(1);
        if args.next().as_deref() == Some(systemprompt::remote::HEADLESS) {
            return Ok(systemprompt::remote::headless(
                args.collect(),
                systemprompt::remote::reference_role(),
            ));
        }
    }
    systemprompt::reference().run()
}
