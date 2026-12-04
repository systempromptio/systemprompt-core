use systemprompt_engine::store::{ArtifactEdit, Change, MessageId, SessionId, Store, StoreError};
use systemprompt_models::session::{ArtifactBody, ArtifactKind, PartBody};

use crate::store::support::{TestResult, empty_reply, session};

fn text(markdown: &str) -> ArtifactBody {
    ArtifactBody::Text {
        markdown: markdown.to_owned(),
    }
}

fn artifact_parts(store: &Store, message_id: &MessageId) -> TestResult<Vec<PartBody>> {
    Ok(store
        .parts(message_id)?
        .into_iter()
        .map(|part| part.body)
        .filter(|body| matches!(body, PartBody::Artifact { .. }))
        .collect())
}

#[test]
fn create_then_update_bumps_the_version_and_keeps_one_part() -> TestResult {
    let store = Store::open_in_memory()?;
    let created = session(&store)?;
    let message_id = empty_reply(&store, &created.id)?;

    let first = store.create_artifact(&created.id, Some(&message_id), "Plan", text("a"))?;
    assert_eq!(first.version, 1);
    assert_eq!(first.message_id.as_ref(), Some(&message_id));

    let second = store.update_artifact(
        &first.id,
        ArtifactEdit {
            base_version: 1,
            title: None,
            body: ArtifactBody::List { items: Vec::new() },
            message_id: Some(message_id.clone()),
        },
    )?;
    assert_eq!(second.version, 2);
    assert_eq!(second.title, "Plan");
    assert_eq!(second.created, first.created);
    assert_eq!(store.get_artifact(&first.id)?, Some(second.clone()));

    let parts = artifact_parts(&store, &message_id)?;
    assert_eq!(
        parts,
        vec![PartBody::Artifact {
            artifact_id: first.id.clone(),
            kind: ArtifactKind::List,
            title: "Plan".into(),
            version: 2,
        }]
    );
    Ok(())
}

#[test]
fn a_stale_update_names_the_current_version() -> TestResult {
    let store = Store::open_in_memory()?;
    let created = session(&store)?;
    let first = store.create_artifact(&created.id, None, "Plan", text("a"))?;
    let edit = |base_version| ArtifactEdit {
        base_version,
        title: Some("Renamed".into()),
        body: text("b"),
        message_id: None,
    };
    store.update_artifact(&first.id, edit(1))?;
    match store.update_artifact(&first.id, edit(1)) {
        Err(StoreError::StaleArtifact {
            base_version,
            current_version,
            ..
        }) => {
            assert_eq!(base_version, 1);
            assert_eq!(current_version, 2);
        },
        other => return Err(format!("expected a stale artifact, got {other:?}").into()),
    }
    assert_eq!(
        store.get_artifact(&first.id)?.map(|found| found.version),
        Some(2)
    );
    Ok(())
}

#[test]
fn a_session_lists_its_artifacts_and_deleting_it_removes_them() -> TestResult {
    let store = Store::open_in_memory()?;
    let created = session(&store)?;
    let other = session(&store)?;
    let a = store.create_artifact(&created.id, None, "A", text("a"))?;
    let b = store.create_artifact(&created.id, None, "B", text("b"))?;
    store.create_artifact(&other.id, None, "C", text("c"))?;

    let listed: Vec<_> = store
        .artifacts(&created.id)?
        .into_iter()
        .map(|found| found.id)
        .collect();
    assert_eq!(listed, vec![a.id.clone(), b.id]);

    assert!(store.delete_session(&created.id)?);
    assert!(store.artifacts(&created.id)?.is_empty());
    assert_eq!(store.get_artifact(&a.id)?, None);
    assert_eq!(store.artifacts(&other.id)?.len(), 1);
    assert!(matches!(
        store.create_artifact(&SessionId::mint(store.ids()), None, "x", text("x")),
        Err(StoreError::NotFound { .. })
    ));
    Ok(())
}

#[test]
fn writes_publish_artifact_changes() -> TestResult {
    let store = Store::open_in_memory()?;
    let created = session(&store)?;
    let message_id = empty_reply(&store, &created.id)?;
    let mut feed = store.subscribe();

    let artifact = store.create_artifact(&created.id, Some(&message_id), "Plan", text("a"))?;
    let Change::ArtifactUpdated(published) = feed.try_recv()? else {
        return Err("expected an artifact update".into());
    };
    assert_eq!(published, artifact);
    let Change::PartUpdated(part) = feed.try_recv()? else {
        return Err("expected the artifact part".into());
    };
    assert_eq!(part.kind(), "artifact");

    assert!(store.delete_artifact(&artifact.id)?);
    let Change::ArtifactRemoved {
        session_id,
        artifact_id,
    } = feed.try_recv()?
    else {
        return Err("expected an artifact removal".into());
    };
    assert_eq!(session_id, created.id);
    assert_eq!(artifact_id, artifact.id);
    Ok(())
}
