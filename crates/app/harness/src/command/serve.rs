//! The `serve` command: the headless composition kept running, with no
//! window and no session, until the process is told to stop.
//!
//! The composition is started over the data root, the active account's
//! instance is awaited until the sync applied it, and one `serving` line is
//! written. From then the live sync keeps the device's manifest, governance
//! and the extensions' appliers current. Cancellation ends the command
//! `completed`; a sync that stops ends it `internal`. The output always ends
//! with one `stopped` line carrying the status the process exits with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{self, Write};
use std::path::PathBuf;

use serde::Serialize;
use systemprompt_traits::CancellationToken;

use crate::command::args::ServeArgs;
use crate::command::compose::Composition;
use crate::command::exit::ExitStatus;
use crate::command::host::HeadlessHost;
use crate::command::stop::{Stop, describe, ready};
use crate::sync::SyncEngine;

/// One line of the `serve` output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServeEvent {
    Serving {
        product: String,
        version: String,
        data_root: PathBuf,
    },
    Stopped {
        outcome: ExitStatus,
        exit_code: u8,
        message: Option<String>,
    },
}

impl ServeEvent {
    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        let line = serde_json::to_string(self).map_err(io::Error::other)?;
        writeln!(out, "{line}")?;
        out.flush()
    }
}

pub async fn serve<W: Write + Send>(
    host: &HeadlessHost,
    args: &ServeArgs,
    cancel: &CancellationToken,
    out: &mut W,
) -> ExitStatus {
    let root = host.root(args.data_root.as_deref());
    let stop = match Composition::start(host, &root) {
        Ok(composition) => {
            let stop = hold(&composition, host, (args, &root.root), cancel, out).await;
            composition.shutdown().await;
            stop
        },
        Err(error) => Stop::new(ExitStatus::Internal, describe(&error)),
    };
    let stopped = ServeEvent::Stopped {
        outcome: stop.status,
        exit_code: stop.status.code(),
        message: stop.message,
    };
    if let Err(error) = stopped.write(out) {
        tracing::warn!(error = %error, "the stopped line could not be written");
    }
    stop.status
}

async fn hold<W: Write + Send>(
    composition: &Composition,
    host: &HeadlessHost,
    given: (&ServeArgs, &PathBuf),
    cancel: &CancellationToken,
    out: &mut W,
) -> Stop {
    let (args, data_root) = given;
    if let Err(stop) = ready(composition, args.sync_timeout, cancel).await {
        return stop;
    }
    let serving = ServeEvent::Serving {
        product: host.info.product.to_owned(),
        version: host.info.version.to_owned(),
        data_root: data_root.clone(),
    };
    if let Err(error) = serving.write(out) {
        return Stop::new(ExitStatus::Internal, describe(&error));
    }
    tracing::info!(root = %data_root.display(), "serving");
    tokio::select! {
        () = cancel.cancelled() => Stop {
            status: ExitStatus::Completed,
            message: None,
        },
        () = ended(&composition.sync) => Stop::new(ExitStatus::Internal, "the sync stopped"),
    }
}

async fn ended(sync: &SyncEngine) {
    let mut status = sync.subscribe();
    while status.changed().await.is_ok() {}
}
