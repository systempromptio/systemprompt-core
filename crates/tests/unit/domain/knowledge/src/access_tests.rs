//! The inheritance rule: `closure`, `inherited`, `subtree`, the caller's
//! level and the stored vocabularies.

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId, UserId};
use systemprompt_knowledge::model::{
    KnowledgeAccessEntry, KnowledgeGrant, KnowledgeLevel as Level, KnowledgeSubject as Subject,
    KnowledgeSubjectKind as SubjectKind, KnowledgeSubjectLevel, KnowledgeTreeNode,
};
use systemprompt_knowledge::{
    ADMIN_ROLE, KnowledgeCaller, closure, inherited, space_level, subtree,
};

fn doc(n: u64) -> KnowledgeDocumentId {
    KnowledgeDocumentId::new(format!("00000000-0000-4000-8000-{n:012}"))
}

fn space() -> KnowledgeSpaceId {
    KnowledgeSpaceId::new("00000000-0000-4000-8000-999999999999")
}

fn node(id: u64, parent: Option<u64>) -> KnowledgeTreeNode {
    KnowledgeTreeNode {
        id: doc(id),
        parent: parent.map(doc),
        inherit_access: true,
    }
}

fn on_doc(document: u64, subject: &Subject, level: Level) -> KnowledgeGrant {
    KnowledgeGrant {
        space: space(),
        document: Some(doc(document)),
        subject: subject.clone(),
        level,
    }
}

fn on_space(subject: &Subject, level: Level) -> KnowledgeGrant {
    KnowledgeGrant {
        space: space(),
        document: None,
        subject: subject.clone(),
        level,
    }
}

fn level_of(entries: &[KnowledgeAccessEntry], document: u64, subject: &Subject) -> Option<Level> {
    entries
        .iter()
        .find(|entry| entry.document == doc(document) && &entry.subject == subject)
        .map(|entry| entry.level)
}

fn subjects_of(entries: &[KnowledgeAccessEntry], document: u64) -> Vec<Subject> {
    entries
        .iter()
        .filter(|entry| entry.document == doc(document))
        .map(|entry| entry.subject.clone())
        .collect()
}

fn owner() -> UserId {
    UserId::new("owner")
}

fn person(name: &str) -> Subject {
    Subject::user(&UserId::new(name))
}

fn held(subject: &Subject, level: Level) -> KnowledgeSubjectLevel {
    KnowledgeSubjectLevel {
        subject: subject.clone(),
        level,
    }
}

// Why: root 1 -> child 2 -> grandchild 3, and a second root 4.
fn tree() -> Vec<KnowledgeTreeNode> {
    vec![
        node(1, None),
        node(2, Some(1)),
        node(3, Some(2)),
        node(4, None),
    ]
}

fn cut(nodes: &mut [KnowledgeTreeNode], document: u64) {
    for node in nodes.iter_mut().filter(|node| node.id == doc(document)) {
        node.inherit_access = false;
    }
}

#[test]
fn an_ungranted_document_is_reached_only_by_the_owner_and_administrators() {
    let entries = closure(&tree(), &[], Some(&owner()));
    for document in 1..=4 {
        assert_eq!(
            subjects_of(&entries, document),
            vec![Subject::user(&owner()), Subject::role(ADMIN_ROLE)],
            "document {document}"
        );
    }
    assert_eq!(level_of(&entries, 1, &person("stranger")), None);
}

#[test]
fn without_an_owner_only_administrators_reach_an_ungranted_document() {
    let entries = closure(&tree(), &[], None);
    assert_eq!(subjects_of(&entries, 1), vec![Subject::role(ADMIN_ROLE)]);
}

#[test]
fn a_space_grant_reaches_every_document() {
    let team = Subject::group("team");
    let entries = closure(&tree(), &[on_space(&team, Level::Read)], None);
    for document in 1..=4 {
        assert_eq!(level_of(&entries, document, &team), Some(Level::Read));
    }
}

#[test]
fn a_grant_on_a_root_reaches_every_descendant() {
    let reader = person("reader");
    let entries = closure(&tree(), &[on_doc(1, &reader, Level::Read)], None);
    for document in 1..=3 {
        assert_eq!(level_of(&entries, document, &reader), Some(Level::Read));
    }
    assert_eq!(level_of(&entries, 4, &reader), None, "another root");
}

#[test]
fn a_grant_on_a_child_keeps_the_parents_subjects() {
    let reader = person("reader");
    let team = Subject::group("team");
    let grants = [
        on_doc(1, &reader, Level::Read),
        on_doc(2, &team, Level::Write),
    ];
    let entries = closure(&tree(), &grants, None);
    assert_eq!(level_of(&entries, 2, &reader), Some(Level::Read));
    assert_eq!(level_of(&entries, 2, &team), Some(Level::Write));
    assert_eq!(level_of(&entries, 3, &reader), Some(Level::Read));
    assert_eq!(level_of(&entries, 3, &team), Some(Level::Write));
    assert_eq!(level_of(&entries, 1, &team), None);
}

#[test]
fn an_own_grant_replaces_the_inherited_level_of_its_subject() {
    let editor = person("editor");
    let grants = [
        on_doc(1, &editor, Level::Manage),
        on_doc(2, &editor, Level::Read),
    ];
    let entries = closure(&tree(), &grants, None);
    assert_eq!(level_of(&entries, 1, &editor), Some(Level::Manage));
    assert_eq!(level_of(&entries, 2, &editor), Some(Level::Read), "lowered");
    assert_eq!(level_of(&entries, 3, &editor), Some(Level::Read));
}

#[test]
fn a_none_grant_removes_a_subject_for_the_subtree_until_granted_again() {
    let reader = person("reader");
    let other = person("other");
    let grants = [
        on_space(&reader, Level::Write),
        on_space(&other, Level::Read),
        on_doc(2, &reader, Level::NoAccess),
        on_doc(3, &reader, Level::Read),
    ];
    let entries = closure(&tree(), &grants, None);
    assert_eq!(level_of(&entries, 1, &reader), Some(Level::Write));
    assert_eq!(level_of(&entries, 2, &reader), None);
    assert_eq!(
        level_of(&entries, 3, &reader),
        Some(Level::Read),
        "granted again"
    );
    assert_eq!(level_of(&entries, 2, &other), Some(Level::Read));
    assert!(
        entries.iter().all(|entry| entry.level != Level::NoAccess),
        "none never reaches the closure"
    );
}

#[test]
fn turning_inheritance_off_cuts_everything_from_above() {
    let reader = person("reader");
    let team = Subject::group("team");
    let mut nodes = tree();
    cut(&mut nodes, 2);
    cut(&mut nodes, 4);
    let grants = [
        on_space(&team, Level::Read),
        on_doc(1, &reader, Level::Read),
        on_doc(3, &person("child"), Level::Write),
    ];
    let entries = closure(&nodes, &grants, Some(&owner()));
    assert_eq!(level_of(&entries, 1, &team), Some(Level::Read));
    assert_eq!(
        subjects_of(&entries, 2),
        vec![Subject::user(&owner()), Subject::role(ADMIN_ROLE)]
    );
    assert_eq!(level_of(&entries, 3, &reader), None);
    assert_eq!(level_of(&entries, 3, &person("child")), Some(Level::Write));
    assert_eq!(level_of(&entries, 4, &team), None, "cut from the space");
}

#[test]
fn inherited_is_what_the_parent_or_the_space_resolves_to() {
    let reader = person("reader");
    let team = Subject::group("team");
    let grants = [
        on_space(&team, Level::Read),
        on_doc(1, &reader, Level::Write),
        on_doc(2, &team, Level::NoAccess),
    ];
    let nodes = tree();
    assert_eq!(
        inherited(&nodes, &grants, &doc(1)),
        vec![held(&team, Level::Read)]
    );
    assert_eq!(
        inherited(&nodes, &grants, &doc(2)),
        vec![held(&reader, Level::Write), held(&team, Level::Read)]
    );
    assert_eq!(
        inherited(&nodes, &grants, &doc(3)),
        vec![held(&reader, Level::Write)]
    );
}

#[test]
fn the_owner_and_administrators_always_manage() {
    let admins = Subject::role(ADMIN_ROLE);
    let grants = [
        on_space(&Subject::user(&owner()), Level::Read),
        on_space(&admins, Level::Read),
        on_doc(2, &admins, Level::NoAccess),
    ];
    let entries = closure(&tree(), &grants, Some(&owner()));
    for document in 1..=3 {
        assert_eq!(
            level_of(&entries, document, &Subject::user(&owner())),
            Some(Level::Manage)
        );
        assert_eq!(level_of(&entries, document, &admins), Some(Level::Manage));
    }
}

#[test]
fn moving_a_document_changes_what_it_inherits() {
    let reader = person("reader");
    let writer = person("writer");
    let grants = [
        on_doc(1, &reader, Level::Read),
        on_doc(4, &writer, Level::Write),
    ];
    let before = closure(&tree(), &grants, None);
    assert_eq!(level_of(&before, 3, &reader), Some(Level::Read));
    let moved = vec![
        node(1, None),
        node(2, Some(4)),
        node(3, Some(2)),
        node(4, None),
    ];
    let after = closure(&moved, &grants, None);
    assert_eq!(level_of(&after, 2, &reader), None);
    assert_eq!(level_of(&after, 3, &reader), None);
    assert_eq!(level_of(&after, 3, &writer), Some(Level::Write));
}

#[test]
fn subtree_lists_the_root_and_every_descendant() {
    let nodes = tree();
    assert_eq!(subtree(&nodes, &doc(1)), vec![doc(1), doc(2), doc(3)]);
    assert_eq!(subtree(&nodes, &doc(3)), vec![doc(3)]);
    assert_eq!(subtree(&nodes, &doc(4)), vec![doc(4)]);
}

#[test]
fn levels_are_ordered_and_round_trip_through_the_stored_value() {
    assert!(Level::NoAccess < Level::Read && Level::Read < Level::Write);
    assert!(Level::Write < Level::Manage);
    for level in [Level::NoAccess, Level::Read, Level::Write, Level::Manage] {
        assert_eq!(Level::from_db(level.as_db()), Some(level));
    }
    assert_eq!(Level::NoAccess.as_db(), 0);
    assert_eq!(Level::from_db(-1), None);
    assert_eq!(Level::from_db(4), None);
    assert_eq!(serde_json::to_string(&Level::NoAccess).unwrap(), "\"none\"");
}

#[test]
fn subject_kinds_round_trip_and_unknown_ones_are_refused() {
    for kind in [SubjectKind::User, SubjectKind::Role, SubjectKind::Group] {
        assert_eq!(SubjectKind::parse(kind.as_db()), Some(kind));
    }
    assert_eq!(SubjectKind::parse("company"), None);
    assert!(!Subject::role("").is_valid());
    assert!(!Subject::group(&"g".repeat(256)).is_valid());
    assert!(Subject::group("team").is_valid());
}

fn caller(user: &str, roles: &[&str], groups: &[&str]) -> KnowledgeCaller {
    KnowledgeCaller {
        user: UserId::new(user),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        groups: groups.iter().map(|group| (*group).to_owned()).collect(),
    }
}

#[test]
fn a_caller_holds_the_highest_level_of_their_user_roles_and_groups() {
    let grants = [
        on_doc(1, &person("ana"), Level::Read),
        on_doc(1, &Subject::role("editor"), Level::Write),
        on_doc(1, &Subject::group("legal"), Level::Manage),
    ];
    let entries = closure(&tree(), &grants, None);
    let first: Vec<_> = entries
        .into_iter()
        .filter(|e| e.document == doc(1))
        .collect();
    assert_eq!(caller("ana", &[], &[]).level_in(&first), Some(Level::Read));
    assert_eq!(
        caller("ana", &["editor"], &[]).level_in(&first),
        Some(Level::Write)
    );
    assert_eq!(
        caller("bo", &[], &["legal"]).level_in(&first),
        Some(Level::Manage)
    );
    assert_eq!(
        caller("bo", &["admin"], &[]).level_in(&first),
        Some(Level::Manage)
    );
    assert_eq!(caller("bo", &[], &[]).level_in(&first), None);
    assert!(KnowledgeCaller::require(Some(Level::Read), Level::Write).is_err());
    assert_eq!(
        KnowledgeCaller::require(Some(Level::Manage), Level::Write).unwrap(),
        Level::Manage
    );
    assert!(KnowledgeCaller::require(None, Level::Read).is_err());
}

#[test]
fn the_space_level_comes_from_ownership_administration_or_space_grants() {
    let grants = [
        on_space(&person("ana"), Level::Write),
        on_space(&Subject::role("viewer"), Level::Read),
        on_space(&person("cy"), Level::NoAccess),
        on_doc(1, &person("bo"), Level::Manage),
    ];
    let level = |c: &KnowledgeCaller| space_level(c, Some(&owner()), &grants);
    assert_eq!(level(&caller("owner", &[], &[])), Some(Level::Manage));
    assert_eq!(level(&caller("x", &["admin"], &[])), Some(Level::Manage));
    assert_eq!(level(&caller("ana", &["viewer"], &[])), Some(Level::Write));
    assert_eq!(level(&caller("x", &["viewer"], &[])), Some(Level::Read));
    assert_eq!(
        level(&caller("bo", &[], &[])),
        None,
        "a document grant is not a space grant"
    );
    assert_eq!(level(&caller("cy", &[], &[])), None);
}
