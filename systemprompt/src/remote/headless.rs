//! The `headless` entry of this binary: the harness's headless commands,
//! `remote` among them, run as the role the instance starts for a `Remote`
//! session.
//!
//! `systemprompt headless remote ...` refuses with exit 77 unless the process
//! was started confined. The secret store is this process's own: the token
//! the instance writes on standard input is never kept for a later process.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{BufReader, stderr, stdin, stdout};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use systemprompt_device::secure::platform_sealer;
use systemprompt_harness::command::{ExitStatus, HeadlessHost, MemorySettings, Streams, execute};
use systemprompt_harness::extension::HostInfo;
use systemprompt_harness::members::REGISTERED;
use systemprompt_traits::CancellationToken;

pub const HEADLESS: &str = "headless";
const PRODUCT: &str = "systemprompt";
const SEALER_APP: &str = "systemprompt-remote-role";

fn host() -> HeadlessHost {
    let root = PathBuf::from(".");
    HeadlessHost {
        info: HostInfo {
            product: PRODUCT,
            display_name: "systemprompt remote role",
            version: env!("CARGO_PKG_VERSION"),
        },
        project_dir: ".systemprompt".to_owned(),
        device_name: "systemprompt remote role".to_owned(),
        data_root: root.clone(),
        home: root,
        documents: None,
        sealer: platform_sealer(SEALER_APP),
        settings: Arc::new(MemorySettings::default()),
        registrations: REGISTERED.to_vec(),
        verdicts_enabled: true,
        search_path: None,
        path_ext: None,
    }
}

// Why: reqwest 0.13 is built with `rustls-no-provider`; the role's clients
// panic unless a process-wide provider is installed before the first one.
fn install_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    if rustls::crypto::ring::default_provider()
        .install_default()
        .is_err()
    {
        tracing::debug!("rustls crypto provider was installed concurrently");
    }
}

#[must_use]
pub fn headless(args: Vec<String>) -> ExitCode {
    install_crypto_provider();
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    else {
        return ExitStatus::Internal.into();
    };
    let host = host();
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
