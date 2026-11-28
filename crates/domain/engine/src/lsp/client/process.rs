//! Starting and stopping the server process. It starts through the session's
//! execution environment, which also keeps it without a console window.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;
use std::path::Path;

use tokio::process::Child;
use tracing::trace;

use crate::environment::host::io_error;
use crate::environment::{ExecutionEnvironment, ProcessSpec};
use crate::lsp::platform;
use crate::lsp::spec::ServerSpec;

pub(super) fn spawn_server(
    environment: &dyn ExecutionEnvironment,
    program: &Path,
    spec: &ServerSpec,
    root: &Path,
) -> io::Result<Child> {
    let process = ProcessSpec {
        program: program.as_os_str().to_owned(),
        args: spec.args.iter().map(Into::into).collect(),
        cwd: root.to_path_buf(),
        env: spec
            .env
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect(),
    };
    environment.spawn(&process).map_err(io_error)
}

pub(super) async fn kill(child: &mut Child) {
    platform::end_tree(child).await;
    if let Err(error) = child.kill().await {
        trace!(%error, "language server already gone");
    }
}
