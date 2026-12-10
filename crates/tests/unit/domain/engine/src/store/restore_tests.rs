//! Rebuilding a store from recorded changes: a baseline of one store's session
//! and its descendants restored into another reads back the same, publishes
//! nothing, and a later baseline drops what the earlier one held and the
//! later one lacks, a descendant session included.

use systemprompt_engine::store::{Change, Recorded, SessionId, Store};
use systemprompt_models::session::{
    ArtifactBody, MessagePage, NewSession, Todo, TodoPriority, TodoStatus,
};

use crate::store::support::{TestResult, assistant, session, user};

fn restated(store: &Store, session: &SessionId, changes: &mut Vec<Change>) -> TestResult {
    let row = store.get_session(session)?.ok_or("the session exists")?;
    changes.push(Change::SessionUpdated(Box::new(row)));
    for entry in store.messages(session, &MessagePage::all())? {
        changes.push(Change::MessageUpdated(entry.message));
        changes.extend(entry.parts.into_iter().map(Change::PartUpdated));
    }
    changes.push(Change::TodosUpdated {
        session_id: session.clone(),
        todos: store.todos(session)?,
    });
    changes.extend(
        store
            .artifacts(session)?
            .into_iter()
            .map(Change::ArtifactUpdated),
    );
    for child in store.child_sessions(session)? {
        restated(store, &child.id, changes)?;
    }
    Ok(())
}

fn baseline(store: &Store, session: &SessionId) -> TestResult<Vec<Change>> {
    let row = store.get_session(session)?.ok_or("the session exists")?;
    let mut changes = Vec::new();
    if let Some(project) = store.get_project(&row.project_id)? {
        changes.push(Change::ProjectUpdated(project));
    }
    restated(store, session, &mut changes)?;
    Ok(changes)
}

fn child(store: &Store, parent: &SessionId) -> TestResult<SessionId> {
    let above = store.get_session(parent)?.ok_or("the parent exists")?;
    let mut new = NewSession::new(above.project_id, "/work/demo");
    new.parent_id = Some(parent.clone());
    let created = store.create_session(new)?;
    user(store, &created.id, "sub-task")?;
    Ok(created.id)
}

fn as_baseline(changes: Vec<Change>) -> impl Iterator<Item = Recorded> {
    changes
        .into_iter()
        .enumerate()
        .map(|(index, change)| Recorded {
            change,
            baseline: index == 0,
        })
}

fn filled(store: &Store) -> TestResult<SessionId> {
    let created = session(store)?;
    let first = user(store, &created.id, "one")?;
    let reply = assistant(store, &created.id, &first, "reply one")?;
    store.replace_todos(
        &created.id,
        &[Todo {
            content: "t".into(),
            status: TodoStatus::Pending,
            priority: TodoPriority::High,
        }],
    )?;
    store.create_artifact(
        &created.id,
        Some(&reply),
        "Plan",
        ArtifactBody::Text {
            markdown: "a".to_owned(),
        },
    )?;
    user(store, &created.id, "two")?;
    Ok(created.id)
}

#[test]
fn a_restored_baseline_reads_back_the_same_and_publishes_nothing() -> TestResult {
    let source = Store::new();
    let id = filled(&source)?;
    let rebuilt = Store::new();
    let mut feed = rebuilt.subscribe();
    rebuilt.restore_recorded(as_baseline(baseline(&source, &id)?));

    assert!(feed.try_recv().is_err(), "a restore publishes nothing");
    assert_eq!(rebuilt.get_session(&id)?, source.get_session(&id)?);
    assert_eq!(
        rebuilt.messages(&id, &MessagePage::all())?,
        source.messages(&id, &MessagePage::all())?
    );
    assert_eq!(rebuilt.todos(&id)?, source.todos(&id)?);
    assert_eq!(rebuilt.artifacts(&id)?, source.artifacts(&id)?);
    assert_eq!(rebuilt.list_projects()?, source.list_projects()?);
    Ok(())
}

#[test]
fn a_later_baseline_drops_what_it_no_longer_holds() -> TestResult {
    let source = Store::new();
    let id = filled(&source)?;
    let rebuilt = Store::new();
    rebuilt.restore(baseline(&source, &id)?);

    let all = source.messages(&id, &MessagePage::all())?;
    let last = all.last().ok_or("a message")?.message.id().clone();
    source.delete_messages_from(&id, &last)?;
    source.replace_todos(&id, &[])?;
    for artifact in source.artifacts(&id)? {
        source.delete_artifact(&artifact.id)?;
    }
    rebuilt.restore_recorded(as_baseline(baseline(&source, &id)?));

    assert!(rebuilt.get_message(&last)?.is_none());
    assert_eq!(rebuilt.messages(&id, &MessagePage::all())?.len(), 2);
    assert_eq!(
        rebuilt.messages(&id, &MessagePage::all())?,
        source.messages(&id, &MessagePage::all())?
    );
    assert!(rebuilt.todos(&id)?.is_empty());
    assert!(rebuilt.artifacts(&id)?.is_empty());
    Ok(())
}

#[test]
fn restored_changes_apply_in_order_and_forgetting_keeps_the_session() -> TestResult {
    let source = Store::new();
    let mut feed = source.subscribe();
    let id = filled(&source)?;
    let mut changes = Vec::new();
    while let Ok(change) = feed.try_recv() {
        changes.push(change);
    }
    let rebuilt = Store::new();
    rebuilt.restore(changes);
    assert_eq!(
        rebuilt.messages(&id, &MessagePage::all())?,
        source.messages(&id, &MessagePage::all())?
    );
    assert_eq!(rebuilt.artifacts(&id)?, source.artifacts(&id)?);

    rebuilt.forget_session(&id);
    assert!(rebuilt.messages(&id, &MessagePage::all())?.is_empty());
    assert!(rebuilt.todos(&id)?.is_empty());
    assert!(rebuilt.get_session(&id)?.is_some());
    Ok(())
}

#[test]
fn a_later_baseline_drops_a_descendant_it_does_not_restate() -> TestResult {
    let source = Store::new();
    let root = filled(&source)?;
    let kept = child(&source, &root)?;
    let dropped = child(&source, &kept)?;
    let rebuilt = Store::new();
    rebuilt.restore_recorded(as_baseline(baseline(&source, &root)?));
    assert_eq!(
        rebuilt.get_session(&dropped)?,
        source.get_session(&dropped)?
    );
    assert_eq!(
        rebuilt.messages(&kept, &MessagePage::all())?,
        source.messages(&kept, &MessagePage::all())?
    );

    source.delete_session(&dropped)?;
    rebuilt.restore_recorded(as_baseline(baseline(&source, &root)?));

    assert!(rebuilt.get_session(&dropped)?.is_none());
    assert!(rebuilt.messages(&dropped, &MessagePage::all()).is_err());
    assert_eq!(rebuilt.get_session(&kept)?, source.get_session(&kept)?);
    assert_eq!(
        rebuilt.messages(&kept, &MessagePage::all())?,
        source.messages(&kept, &MessagePage::all())?
    );
    assert_eq!(
        rebuilt.messages(&root, &MessagePage::all())?,
        source.messages(&root, &MessagePage::all())?
    );
    Ok(())
}
