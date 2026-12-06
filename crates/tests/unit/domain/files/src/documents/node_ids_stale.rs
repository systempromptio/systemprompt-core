//! Stored node ids meet a re-projection whose nodes moved or changed: an id
//! stays only on a node with the stored hash, equal nodes keep their order,
//! and a projection that matches its entries is labelled exactly by path.

use std::collections::BTreeMap;

use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::codecs::MarkdownCodec;
use systemprompt_files::documents::models::NodeIdEntry;
use systemprompt_files::documents::nodes::{
    NodeIdMinter, flatten, mint_all, path_of, to_paths, with_ids,
};
use systemprompt_identifiers::DocumentNodeId;
use systemprompt_provider_contracts::documents::{
    ContentAs, DocumentCodec, DocumentFormat, EditOp, NodeKind, NodeTarget, Projection,
    ProjectionNode, QuoteTarget, TargetError, UNLABELLED_ATTR, content_hash, hash8,
    resolve_targets,
};

fn project(markdown: &str) -> Projection {
    MarkdownCodec.project(markdown.as_bytes()).expect("project")
}

fn minted(projection: &Projection) -> Vec<NodeIdEntry> {
    mint_all(projection, &mut NodeIdMinter::new("w".to_owned(), 0))
}

fn hash_at(projection: &Projection, path: &str) -> String {
    projection
        .nodes()
        .find(|node| node.id.as_str() == path)
        .map(|node| node.hash8.clone())
        .unwrap_or_else(|| panic!("no node at {path}"))
}

fn stored(projection: &Projection, blocks: &[(&str, &str, String)]) -> Vec<NodeIdEntry> {
    let mut entries: Vec<NodeIdEntry> = minted(projection)
        .into_iter()
        .filter(|entry| !entry.path.as_str().starts_with("block["))
        .collect();
    entries.extend(blocks.iter().map(|(path, id, hash8)| NodeIdEntry {
        node_id: DocumentNodeId::new(*id),
        path: DocumentNodeId::new(*path),
        hash8: hash8.clone(),
    }));
    entries
}

fn id_at(projection: &Projection, path: &str) -> String {
    projection
        .nodes()
        .find(|node| path_of(node) == path)
        .map(|node| node.id.to_string())
        .unwrap_or_else(|| panic!("no node at {path}"))
}

fn replace(node: &str) -> EditOp {
    EditOp::ReplaceText {
        node: NodeTarget::Id(DocumentNodeId::new(node)),
        expected_hash: None,
        text: "x".to_owned(),
        content_as: ContentAs::Text,
    }
}

#[test]
fn ids_stored_before_an_html_block_became_a_block_stay_on_their_own_blocks() {
    let paths = project("<div>x</div>\n\n# Plan\n\nPara.\n\nEnd.\n");
    let entries = stored(
        &paths,
        &[
            ("block[1]", "heading", "00000000".to_owned()),
            ("block[2]", "para", hash_at(&paths, "block[3]")),
            ("block[3]", "end", hash_at(&paths, "block[4]")),
        ],
    );
    let ids = with_ids(paths, &entries);
    assert_eq!(id_at(&ids, "block[3]"), "para");
    assert_eq!(id_at(&ids, "block[4]"), "end");
    assert_eq!(
        id_at(&ids, "block[1]"),
        "block[1]",
        "the raw block takes no id"
    );
    assert_eq!(
        id_at(&ids, "block[2]"),
        "block[2]",
        "the changed heading takes no id"
    );
    assert!(
        ids.nodes()
            .filter(|node| node.id.as_str().starts_with("block["))
            .all(ProjectionNode::is_unlabelled)
    );
    assert!(
        !ids.nodes().any(|node| node.id.as_str() == "heading"),
        "the old heading id names nothing, never a neighbour"
    );
    assert!(matches!(
        to_paths(vec![replace("block[2]")], &ids),
        Err(DocumentsError::UnknownNode { .. })
    ));
    assert!(to_paths(vec![replace("para")], &ids).is_ok());
}

#[test]
fn a_heading_before_an_html_block_keeps_its_stored_id() {
    let paths = project("# Plan\n\n<div>x</div>\n\nPara.\n");
    let entries = stored(
        &paths,
        &[
            ("block[1]", "heading", hash_at(&paths, "block[1]")),
            ("block[2]", "para", "00000000".to_owned()),
        ],
    );
    let ids = with_ids(paths, &entries);
    assert_eq!(
        id_at(&ids, "block[1]"),
        "heading",
        "a comment anchored to the heading id still finds the heading"
    );
    assert!(!ids.nodes().any(|node| node.id.as_str() == "para"));
}

#[test]
fn equal_nodes_keep_their_stored_order() {
    let before = project("Same.\n\nSame.\n");
    let earlier = minted(&before);
    let first = earlier
        .iter()
        .find(|entry| entry.path.as_str() == "block[1]")
        .expect("first")
        .node_id
        .to_string();
    let second = earlier
        .iter()
        .find(|entry| entry.path.as_str() == "block[2]")
        .expect("second")
        .node_id
        .to_string();
    let ids = with_ids(project("A.\n\nSame.\n\nSame.\n"), &earlier);
    assert_eq!(id_at(&ids, "block[2]"), first);
    assert_eq!(id_at(&ids, "block[3]"), second);
    assert_eq!(id_at(&ids, "block[1]"), "block[1]");
}

#[test]
fn a_document_without_html_is_labelled_exactly_by_path() {
    let paths =
        project("# Plan\n\nSame.\n\nSame.\n\n- one\n- one\n\n| a | a |\n|---|---|\n| 1 | 1 |\n");
    let entries = minted(&paths);
    let ids = with_ids(paths.clone(), &entries);
    let labelled: Vec<(String, String)> = flatten(&ids)
        .into_iter()
        .map(|flat| (path_of(flat.node).to_owned(), flat.node.id.to_string()))
        .collect();
    let by_path: Vec<(String, String)> = entries
        .iter()
        .map(|entry| (entry.path.to_string(), entry.node_id.to_string()))
        .collect();
    assert_eq!(labelled, by_path);
    assert!(!ids.nodes().any(ProjectionNode::is_unlabelled));
}

fn shared_path_id() -> Projection {
    let paths = project("<div>x</div>\n\n# Plan\n\nPara.\n");
    let entries = stored(
        &paths,
        &[
            ("block[1]", "raw", "00000000".to_owned()),
            ("block[2]", "block[2]", hash_at(&paths, "block[3]")),
        ],
    );
    with_ids(paths, &entries)
}

#[test]
fn a_stored_path_id_shared_with_an_unlabelled_node_resolves_to_the_labelled_node() {
    let ids = shared_path_id();
    let held: Vec<(&str, bool)> = ids
        .nodes()
        .filter(|node| node.id.as_str() == "block[2]")
        .map(|node| (path_of(node), node.is_unlabelled()))
        .collect();
    assert_eq!(held, vec![("block[2]", true), ("block[3]", false)]);
    let anchor = ids
        .find(&DocumentNodeId::new("block[2]"))
        .expect("labelled node");
    assert_eq!(
        path_of(anchor),
        "block[3]",
        "an anchor stays on its own block"
    );
    let ops = to_paths(vec![replace("block[2]")], &ids).expect("labelled id resolves");
    assert!(matches!(
        ops.as_slice(),
        [EditOp::ReplaceText { node: NodeTarget::Id(path), .. }] if path.as_str() == "block[3]"
    ));
}

#[test]
fn an_id_held_only_by_an_unlabelled_node_is_unknown() {
    let ids = shared_path_id();
    let raw = DocumentNodeId::new("block[1]");
    assert!(
        ids.nodes()
            .any(|node| node.id == raw && node.is_unlabelled())
    );
    assert!(ids.find(&raw).is_none());
    assert!(matches!(
        to_paths(vec![replace("block[1]")], &ids),
        Err(DocumentsError::UnknownNode { .. })
    ));
}

fn quote(find: &str) -> EditOp {
    EditOp::InsertAfter {
        node: NodeTarget::Find(QuoteTarget {
            find: find.to_owned(),
            nth: None,
            within: None,
        }),
        kind: NodeKind::Paragraph,
        text: "x".to_owned(),
        content_as: ContentAs::Text,
    }
}

fn leaf(id: &str, text: &str, unlabelled: bool) -> ProjectionNode {
    ProjectionNode {
        id: DocumentNodeId::new(id),
        kind: NodeKind::Paragraph,
        text: Some(text.to_owned()),
        hash8: hash8(text),
        children: Vec::new(),
        attrs: if unlabelled {
            BTreeMap::from([(UNLABELLED_ATTR.to_owned(), "true".to_owned())])
        } else {
            BTreeMap::new()
        },
    }
}

fn quoted(root: Vec<ProjectionNode>) -> Projection {
    Projection {
        format: DocumentFormat::Markdown,
        root,
        content_sha256: content_hash(b""),
    }
}

#[test]
fn a_quote_found_only_in_an_unlabelled_node_resolves_to_no_target() {
    let ids = quoted(vec![
        leaf("block[2]", "Plan", true),
        leaf("kept", "Para.", false),
    ]);
    assert!(matches!(
        resolve_targets(&ids, vec![quote("Plan")]),
        Err(TargetError::FindNone { closest: None, .. })
    ));
}

#[test]
fn a_quote_in_an_unlabelled_and_a_labelled_node_resolves_to_the_labelled_one() {
    let ids = quoted(vec![
        leaf("block[2]", "Note one.", true),
        leaf("kept", "Note two.", false),
    ]);
    let resolved = resolve_targets(&ids, vec![quote("Note")]).expect("labelled hit");
    assert!(matches!(
        resolved.ops.as_slice(),
        [EditOp::InsertAfter { node: NodeTarget::Id(id), .. }] if id.as_str() == "kept"
    ));
}
