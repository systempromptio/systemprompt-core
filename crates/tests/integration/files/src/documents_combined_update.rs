//! A combined rename and move is one write: a move the agent rules refuse or
//! a name taken in the destination leaves the name and folder unchanged and
//! records no path change, hint or notification, and an update that changes
//! nothing is refused before the document is read.

use std::sync::Arc;
use std::time::Duration;

use systemprompt_events::Broadcaster;
use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::agents::{AgentAccessPolicy, AgentRefusal};
use systemprompt_files::documents::service::{
    DRIVE_HINT_INTERVAL, FolderMove, NewFolderRequest, UpdateRequest,
};
use systemprompt_identifiers::{ConnectionId, DocumentFolderId, DocumentId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::DocumentDriveChangedEvent;
use systemprompt_test_fixtures::test_db_pool;
use tempfile::TempDir;
use tokio::sync::mpsc;

use crate::documents_agent_fixture::{agent_refusal, document};
use crate::documents_agent_moves::Hooks;
use crate::documents_service_fixture::{
    GroupSource, Harness, RoleDirectory, allow, harness, harness_with_policy, person, trace, unique,
};

async fn new_folder(h: &Harness, owner: &AuthenticatedUser, name: &str) -> DocumentFolderId {
    h.service
        .create_folder(
            owner,
            NewFolderRequest {
                parent: None,
                name: unique(name),
            },
            &trace(),
        )
        .await
        .expect("folder")
        .id
}

async fn path_changes(id: &DocumentId) -> i64 {
    let db = test_db_pool().await;
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM document_path_changes WHERE document_id = $1::text::uuid",
    )
    .bind(id.as_str())
    .fetch_one(db.write_pool().as_ref())
    .await
    .expect("path changes")
}

async fn outbox_rows(id: &DocumentId) -> i64 {
    let db = test_db_pool().await;
    sqlx::query_scalar("SELECT COUNT(*) FROM event_outbox WHERE fact::text LIKE '%' || $1 || '%'")
        .bind(id.as_str())
        .fetch_one(db.write_pool().as_ref())
        .await
        .expect("outbox rows")
}

async fn drive_hints(
    h: &Harness,
    who: &AuthenticatedUser,
    work: impl std::future::Future,
) -> usize {
    tokio::time::sleep(DRIVE_HINT_INTERVAL * 2 + Duration::from_millis(300)).await;
    let (tx, mut rx) = mpsc::channel(64);
    assert!(
        h.broadcasters
            .agui
            .register(&who.id, &ConnectionId::generate(), tx)
            .await
    );
    work.await;
    let deadline = tokio::time::Instant::now() + DRIVE_HINT_INTERVAL * 2 + Duration::from_secs(1);
    let mut hints = 0;
    while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        if format!("{frame:?}").contains(DocumentDriveChangedEvent::NAME) {
            hints += 1;
        }
    }
    hints
}

#[tokio::test]
async fn a_combined_update_the_agent_rules_refuse_leaves_name_and_folder() {
    let hooks = Arc::new(Hooks::default());
    let h = harness_with_policy(
        test_db_pool().await,
        (allow(), GroupSource::new(&[]), RoleDirectory::default()),
        Arc::new(TempDir::new().expect("tempdir")),
        DocumentsConfig::default(),
        Some(Arc::clone(&hooks) as Arc<dyn AgentAccessPolicy>),
    );
    let owner = person("combined-refused-owner");
    let fenced = new_folder(&h, &owner, "combined-fenced").await;
    if let Ok(mut blocked) = hooks.blocked.lock() {
        blocked.push(fenced.to_string());
    }
    let id = document(&h, &owner).await;
    let before = h
        .service
        .get(&owner, &id, &trace())
        .await
        .expect("the owner reads")
        .document;
    let changes = path_changes(&id).await;

    let refused = h
        .service
        .update(
            &owner,
            &id,
            UpdateRequest {
                name: Some(unique("combined-refused")),
                folder: FolderMove::Into(fenced),
            },
            &trace(),
        )
        .await
        .expect_err("the agent rules refuse the move");
    assert!(
        matches!(
            agent_refusal(&refused),
            Some(AgentRefusal::MoveRefused { .. })
        ),
        "{refused:?}"
    );

    let after = h
        .service
        .get(&owner, &id, &trace())
        .await
        .expect("the owner reads")
        .document;
    assert_eq!(
        after.name, before.name,
        "the refused update renamed nothing"
    );
    assert_eq!(after.folder_id, before.folder_id);
    assert_eq!(path_changes(&id).await, changes);
}

#[tokio::test]
async fn a_combined_update_onto_a_taken_name_leaves_the_name_and_records_nothing() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("combined-taken-owner");
    let destination = new_folder(&h, &owner, "combined-destination").await;
    let holder = document(&h, &owner).await;
    let taken = unique("combined-taken");
    h.service
        .rename(&owner, &holder, &taken, &trace())
        .await
        .expect("name the holder");
    h.service
        .move_to(&owner, &holder, Some(&destination), &trace())
        .await
        .expect("the holder lands in the destination");
    let id = document(&h, &owner).await;
    let before = h
        .service
        .get(&owner, &id, &trace())
        .await
        .expect("the owner reads")
        .document;
    let changes = path_changes(&id).await;
    let notices = outbox_rows(&id).await;

    let mut refused = None;
    let hints = drive_hints(&h, &owner, async {
        refused = Some(
            h.service
                .update(
                    &owner,
                    &id,
                    UpdateRequest {
                        name: Some(taken.clone()),
                        folder: FolderMove::Into(destination.clone()),
                    },
                    &trace(),
                )
                .await,
        );
    })
    .await;
    let Some(Err(DocumentsError::NameTaken { name })) = &refused else {
        panic!("expected NameTaken, got {refused:?}");
    };
    let held = h
        .service
        .get(&owner, &holder, &trace())
        .await
        .expect("the owner reads the holder")
        .document;
    assert_eq!(name, &held.name, "the refusal names the name as stored");

    let after = h
        .service
        .get(&owner, &id, &trace())
        .await
        .expect("the owner reads")
        .document;
    assert_eq!(after.name, before.name, "the failed update renamed nothing");
    assert_eq!(after.folder_id, before.folder_id);
    assert_eq!(path_changes(&id).await, changes, "no path change recorded");
    assert_eq!(outbox_rows(&id).await, notices, "no notification written");
    assert_eq!(hints, 0, "no drive hint sent");
}

#[tokio::test]
async fn an_update_that_changes_nothing_is_refused_without_reading() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("empty-update-owner");
    let stranger = person("empty-update-stranger");
    let id = document(&h, &owner).await;
    let empty = UpdateRequest {
        name: None,
        folder: FolderMove::Keep,
    };

    for who in [&stranger, &owner] {
        let refused = h
            .service
            .update(who, &id, empty.clone(), &trace())
            .await
            .expect_err("an empty update is refused");
        assert!(
            matches!(refused, DocumentsError::InvalidParams { .. }),
            "{refused:?}"
        );
    }
}
