//! Start-up reconciliation: what a stopped process left in the store.
//!
//! A session whose holder stopped while its working copy was still being
//! made is marked refused, and the copy it left is removed when it holds no
//! work; a session whose holder stopped gives up its writer slot. Both run
//! once per engine, before its first start or resume, so a crash in placement
//! never leaves a `Pending` session or an orphaned working copy forever, and
//! again whenever sessions arrive from the record: after a host restores its
//! session index (`Engine::reconcile`) and after a session is loaded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::environment::HostEnvironment;
use crate::store::SessionId;
use crate::workspace::isolation::{BaseRef, BranchName, Cleanup, IsolatedCopy};
use systemprompt_models::sessions::SessionIsolation;

use super::isolate::WORKTREES;
use super::{holder, persist, record};
use crate::run::inner::Inner;

const ABANDONED: &str = "the process placing this session stopped before its working copy was made";

struct Stale {
    id: SessionId,
    directory: PathBuf,
    pending: bool,
}

pub(crate) async fn once(inner: &Arc<Inner>) {
    inner.reconciled.get_or_init(|| sweep(inner)).await;
}

pub(crate) async fn sweep(inner: &Arc<Inner>) {
    let found = inner
        .db
        .run(move |store| {
            let mut stale = Vec::new();
            for project in store.list_projects()? {
                for session in store.root_sessions(&project.id, false)? {
                    let Some(token) = record::holder(&session) else {
                        continue;
                    };
                    if holder::alive(token) {
                        continue;
                    }
                    let pending =
                        matches!(record::isolation(&session), Ok(SessionIsolation::Pending));
                    stale.push(Stale {
                        id: session.id.clone(),
                        directory: session.directory.clone(),
                        pending,
                    });
                }
            }
            Ok(stale)
        })
        .await;
    let stale = match found {
        Ok(stale) => stale,
        Err(error) => {
            tracing::warn!(error = %error, "the start-up reconciliation could not read the store");
            return;
        },
    };
    for session in stale {
        let done = if session.pending {
            orphan(inner, &session.id, &session.directory).await;
            persist::refuse(&inner.db, &session.id, ABANDONED).await
        } else {
            persist::release_writer(&inner.db, &session.id).await
        };
        match done {
            Ok(()) => {
                tracing::info!(session = %session.id, "a session left by a stopped process was reconciled");
            },
            Err(error) => {
                tracing::warn!(session = %session.id, error = %error, "a session left by a stopped process was not reconciled");
            },
        }
    }
}

async fn orphan(inner: &Inner, id: &SessionId, directory: &Path) {
    let path = inner.paths.data.join(WORKTREES).join(id.as_str());
    if !tokio::fs::try_exists(&path).await.unwrap_or(true) {
        return;
    }
    let Ok(branch) = BranchName::for_session(id) else {
        return;
    };
    let copy = IsolatedCopy {
        session: id.clone(),
        repository: directory.to_path_buf(),
        path,
        branch,
        base: BaseRef {
            name: "HEAD".to_owned(),
            commit: String::new(),
        },
    };
    if let Err(error) = copy
        .remove(&HostEnvironment::new(), Cleanup::IfNothingHeld)
        .await
    {
        tracing::warn!(session = %id, error = %error, "an orphaned working copy was kept");
    }
}
