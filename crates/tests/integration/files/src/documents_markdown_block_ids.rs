use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::model::Media;
use systemprompt_files::documents::models::{CommentAnchor, NewComment};
use systemprompt_files::documents::nodes::path_of;
use systemprompt_files::documents::revision::CommitBody;
use systemprompt_files::documents::service::{CommentPolicy, CommitRequest, ImportRequest};
use systemprompt_identifiers::{DocumentId, DocumentNodeId, DocumentRevisionId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{
    ContentAs, DocumentFormat, EditOp, NodeTarget, Projection, ProjectionNode,
};
use systemprompt_test_fixtures::test_db_pool;

use crate::documents_collab::Collab;
use crate::documents_collab_live_fixture::{edit, live, live_collab, open_session};
use crate::documents_service_fixture::{api_author, person, trace, unique};

const MARKDOWN: &str = "# Plan\n\nFirst paragraph.\n\n- item one\n- item two\n";

async fn markdown_document(c: &Collab, owner: &AuthenticatedUser) -> DocumentId {
    let (document, _) = c
        .documents
        .import(
            owner,
            ImportRequest {
                folder: None,
                name: unique("block-ids"),
                format: Some(DocumentFormat::Markdown),
                mime_type: None,
                bytes: MARKDOWN.as_bytes().to_vec(),
                author: api_author(),
                message: None,
            },
            &trace(),
        )
        .await
        .expect("import markdown");
    document.id
}

async fn head(
    c: &Collab,
    owner: &AuthenticatedUser,
    document: &DocumentId,
) -> (DocumentRevisionId, Projection) {
    let (revision, projection) = c
        .documents
        .project(owner, document, None, &trace())
        .await
        .expect("project head");
    (revision.id, projection)
}

fn at_path<'a>(projection: &'a Projection, path: &str) -> &'a ProjectionNode {
    projection
        .nodes()
        .find(|node| path_of(node) == path)
        .unwrap_or_else(|| panic!("no node at {path}"))
}

fn replace(node: &str, expected_hash: Option<String>, text: &str) -> EditOp {
    EditOp::ReplaceText {
        node: NodeTarget::Id(DocumentNodeId::new(node)),
        expected_hash,
        text: text.to_owned(),
        content_as: ContentAs::Text,
    }
}

async fn commit_ops(
    c: &Collab,
    owner: &AuthenticatedUser,
    document: &DocumentId,
    base: &DocumentRevisionId,
    ops: Vec<EditOp>,
) -> Result<(), DocumentsError> {
    c.documents
        .commit(
            owner,
            CommitRequest {
                document_id: document.clone(),
                base_revision: Some(base.clone()),
                body: CommitBody::Ops(ops),
                author: api_author(),
                message: None,
                lock_holder: None,
                comments: CommentPolicy::detach(),
                op_id: None,
                media: Media::new(),
            },
            &trace(),
        )
        .await
        .map(|_| ())
}

async fn insert_above_first_paragraph(
    c: &Collab,
    owner: &AuthenticatedUser,
    document: &DocumentId,
) -> Projection {
    let (base, projection) = head(c, owner, document).await;
    let title = at_path(&projection, "line[1]");
    commit_ops(
        c,
        owner,
        document,
        &base,
        vec![replace(
            title.id.as_str(),
            Some(title.hash8.clone()),
            "# Plan\n\nInserted paragraph.",
        )],
    )
    .await
    .expect("a line edit lands");
    head(c, owner, document).await.1
}

#[tokio::test]
async fn a_stale_block_path_is_refused_by_the_rest_edits() {
    let c = live_collab().await;
    let owner = person("block-ids-rest");
    let document = markdown_document(&c, &owner).await;
    let after = insert_above_first_paragraph(&c, &owner, &document).await;
    let (base, _) = head(&c, &owner, &document).await;
    let second = at_path(&after, "block[2]");
    assert_ne!(second.id.as_str(), "block[2]");
    let refused = commit_ops(
        &c,
        &owner,
        &document,
        &base,
        vec![replace("block[2]", Some(second.hash8.clone()), "taken")],
    )
    .await;
    assert!(
        matches!(&refused, Err(DocumentsError::UnknownNode { node }) if node.as_str() == "block[2]"),
        "{refused:?}"
    );
    let (unchanged, _) = head(&c, &owner, &document).await;
    assert_eq!(unchanged, base);
}

#[tokio::test]
async fn a_stale_block_path_is_refused_by_the_live_ops() {
    let c = live_collab().await;
    let owner = person("block-ids-live-stale");
    let document = markdown_document(&c, &owner).await;
    let after = insert_above_first_paragraph(&c, &owner, &document).await;
    open_session(&c, &owner, &document).await;
    let second = at_path(&after, "block[2]").clone();
    let refused = edit(
        &c,
        &owner,
        &document,
        vec![replace("block[2]", Some(second.hash8.clone()), "taken")],
    )
    .await;
    assert!(refused.is_err(), "{refused:?}");
    let open = live(&c, &owner, &document).await;
    assert_eq!(
        open.find(&second.id).and_then(|node| node.text.clone()),
        second.text
    );
}

#[tokio::test]
async fn an_outline_id_is_a_live_block_id_in_a_session() {
    let c = live_collab().await;
    let owner = person("block-ids-live-edit");
    let document = markdown_document(&c, &owner).await;
    open_session(&c, &owner, &document).await;
    let open = live(&c, &owner, &document).await;
    let paragraph = at_path(&open, "block[2]").clone();
    edit(
        &c,
        &owner,
        &document,
        vec![replace(
            paragraph.id.as_str(),
            Some(paragraph.hash8.clone()),
            "Rewritten.",
        )],
    )
    .await
    .expect("the live op lands")
    .expect("a live session");
    let after = live(&c, &owner, &document).await;
    assert_eq!(
        after.find(&paragraph.id).and_then(|node| node.text.clone()),
        Some("Rewritten.".to_owned())
    );
}

#[tokio::test]
async fn a_retired_outline_id_is_refused_and_its_comment_detaches() {
    let c = live_collab().await;
    let owner = person("block-ids-retired");
    let document = markdown_document(&c, &owner).await;
    let (base, _) = head(&c, &owner, &document).await;
    let refused = commit_ops(
        &c,
        &owner,
        &document,
        &base,
        vec![replace("h[1]", None, "taken")],
    )
    .await;
    assert!(refused.is_err(), "{refused:?}");

    let pool = test_db_pool().await.pool();
    let mut conn = pool.acquire().await.expect("connection");
    let legacy =
        c.h.repos
            .comments
            .insert(
                &mut conn,
                NewComment {
                    document_id: document.clone(),
                    anchor: CommentAnchor {
                        node: DocumentNodeId::new("h[1]"),
                        find: Some("Plan".to_owned()),
                        nth: None,
                        cells: None,
                    },
                    range: None,
                    author_user_id: owner.id.clone(),
                    body: "anchored before the outline changed".to_owned(),
                    mentions: Vec::new(),
                    parent_id: None,
                    via_agent: None,
                    context_id: None,
                    client_id: None,
                },
            )
            .await
            .expect("a comment from an older client");
    drop(conn);
    insert_above_first_paragraph(&c, &owner, &document).await;
    let comments = c
        .documents
        .comments(&owner, &document, &trace())
        .await
        .expect("comments");
    let held = comments
        .iter()
        .find(|comment| comment.id == legacy.id)
        .expect("the comment is listed");
    assert_eq!(held.anchor.find, None);
}

#[tokio::test]
async fn path_shaped_ids_of_an_older_revision_follow_their_block() {
    let c = live_collab().await;
    let owner = person("block-ids-legacy");
    let document = markdown_document(&c, &owner).await;
    let (base, _) = head(&c, &owner, &document).await;
    let pool = test_db_pool().await.pool();
    sqlx::query(
        "DELETE FROM document_node_ids
         WHERE revision_id = $1::uuid
           AND (path LIKE 'block[%' OR path LIKE 'row[%' OR path LIKE 'cell[%')",
    )
    .bind(base.as_str())
    .execute(&*pool)
    .await
    .expect("drop the outline ids, as before the outline existed");
    let (_, legacy) = head(&c, &owner, &document).await;
    let first = legacy
        .find(&DocumentNodeId::new("block[2]"))
        .expect("the older revision reads its path as the id");
    assert_eq!(first.text.as_deref(), Some("First paragraph."));

    let after = insert_above_first_paragraph(&c, &owner, &document).await;
    let moved = after
        .find(&DocumentNodeId::new("block[2]"))
        .expect("the id follows its block");
    assert_eq!(path_of(moved), "block[3]");
    assert_eq!(moved.text.as_deref(), Some("First paragraph."));
    assert_ne!(at_path(&after, "block[2]").id.as_str(), "block[2]");
}
