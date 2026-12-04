//! The `systemprompt` binary: the CLI over `reference()`, the kernel and every
//! capability this build enables, and the `headless` entry the `Remote`
//! runtime starts this same binary as.
//!
//! The capability crates are linked through this crate's library, which
//! re-exports each of them, so their link-time registrations are present.
//! This binary is the composition root of its headless role, so the role's
//! host id, brand and project layout are named here. The role registers
//! core's device members except routines, whose instance routes this build
//! does not supply.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::process::ExitCode;

#[cfg(feature = "remote-runtime")]
fn remote_role() -> systemprompt::remote::HeadlessRole {
    use systemprompt_harness::contract::Dependencies;
    use systemprompt_harness::extension::HostInfo;
    use systemprompt_harness::members::core_members;
    use systemprompt_harness::members::routines::RoutinesExtension;

    systemprompt::remote::HeadlessRole {
        host: systemprompt_identifiers::HostId::new("harness"),
        info: HostInfo {
            product: "systemprompt",
            display_name: "systemprompt remote role",
            version: env!("CARGO_PKG_VERSION"),
        },
        layout: systemprompt_engine::config::Layout::new(".systemprompt", "harness.json"),
        registrations: core_members()
            .into_iter()
            .filter(|registration| registration.id != RoutinesExtension::ID)
            .collect(),
        seeds: Dependencies::new(),
    }
}

fn main() -> Result<ExitCode, systemprompt::RunError> {
    #[cfg(feature = "remote-runtime")]
    {
        let mut args = std::env::args().skip(1);
        if args.next().as_deref() == Some(systemprompt::remote::HEADLESS) {
            return Ok(systemprompt::remote::headless(
                args.collect(),
                remote_role(),
            ));
        }
    }
    systemprompt::reference().run()
}
