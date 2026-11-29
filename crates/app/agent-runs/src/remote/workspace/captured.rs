//! A bounded host-side command: [`run_captured`] runs it leading a process
//! group of its own and reads at most `max_bytes` of its output within
//! `timeout`; past either bound the whole group is killed and waited for before
//! the error is returned. [`written_bytes`] measures what a role's writable
//! roots hold.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::Command;

use super::checkout::tree_size;
use crate::execute::{KillGuard, place_in_own_process_group};

const GROUP_GONE: Duration = Duration::from_secs(5);

pub(crate) async fn written_bytes(roots: &[&Path]) -> std::io::Result<u64> {
    let roots: Vec<PathBuf> = roots.iter().map(|root| root.to_path_buf()).collect();
    tokio::task::spawn_blocking(move || {
        roots.iter().try_fold(0u64, |total, root| {
            Ok(total.saturating_add(tree_size(root)?))
        })
    })
    .await
    .map_err(std::io::Error::other)?
}

async fn stop(child: &mut tokio::process::Child, group: &KillGuard) {
    group.kill_group();
    if let Err(error) = child.wait().await {
        tracing::warn!(%error, "a killed git step was not waited for");
    }
    group.wait_gone(GROUP_GONE).await;
}

pub async fn run_captured(
    mut command: Command,
    max_bytes: u64,
    timeout: Duration,
) -> std::io::Result<(Vec<u8>, ExitStatus)> {
    command.stdout(Stdio::piped()).stderr(Stdio::null());
    place_in_own_process_group(command.as_std_mut());
    let mut child = command.spawn()?;
    let group = KillGuard::of(&child);
    let stdout = child.stdout.take();
    let captured = tokio::time::timeout(timeout, async {
        let mut out = Vec::new();
        if let Some(stdout) = stdout {
            stdout
                .take(max_bytes.saturating_add(1))
                .read_to_end(&mut out)
                .await?;
        }
        if u64::try_from(out.len()).unwrap_or(u64::MAX) > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("the command wrote more than {max_bytes} bytes"),
            ));
        }
        Ok(out)
    })
    .await;
    let out = match captured {
        Ok(Ok(out)) => out,
        Ok(Err(error)) => {
            stop(&mut child, &group).await;
            return Err(error);
        },
        Err(_elapsed) => {
            stop(&mut child, &group).await;
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "the command did not finish within {} seconds",
                    timeout.as_secs()
                ),
            ));
        },
    };
    match tokio::time::timeout(timeout, child.wait()).await {
        Ok(status) => Ok((out, status?)),
        Err(_elapsed) => {
            stop(&mut child, &group).await;
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "the command did not exit within {} seconds",
                    timeout.as_secs()
                ),
            ))
        },
    }
}
