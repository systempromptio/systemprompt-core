use systemprompt_drive::collab::LiveReplica;
use systemprompt_drive::collab::rich::LiveDocument;
use systemprompt_files::documents::codecs::MODEL_BLOCKS_ATTR;
use systemprompt_files::documents::collab::{ApplyRequest, Checkpoint, JoinMode, Joined};
use systemprompt_files::documents::models::CommentAnchor;
use systemprompt_files::documents::service::{CommentRequest, ImportRequest};
use systemprompt_identifiers::{DocumentId, DocumentNodeId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{DocumentFormat, Projection};

use crate::documents_collab::Collab;
use crate::documents_collab_live_fixture::{live, live_collab, seeded};
use crate::documents_service_fixture::{api_author, person, trace, unique};

const MARKDOWN: &str = "# Plan\n\nFirst paragraph.\n\n- item one\n- item two\n";
const WITH_HTML: &str =
    "<div>top</div>\n\n# Plan\n\nFirst paragraph.\n\n<div>a</div>\n\n<div>b</div>\n\nLast.\n";

async fn markdown_document(c: &Collab, owner: &AuthenticatedUser, source: &str) -> DocumentId {
    let (document, _) = c
        .documents
        .import(
            owner,
            ImportRequest {
                folder: None,
                name: unique("anchors"),
                format: Some(DocumentFormat::Markdown),
                mime_type: None,
                bytes: source.as_bytes().to_vec(),
                author: api_author(),
                message: None,
            },
            &trace(),
        )
        .await
        .expect("import markdown");
    document.id
}

async fn join(
    c: &Collab,
    owner: &AuthenticatedUser,
    document: &DocumentId,
) -> (Joined, LiveReplica) {
    let joined = c
        .collab
        .join(owner, document, JoinMode::Edit, &trace())
        .await
        .expect("join");
    let replica = LiveReplica::open(&joined.snapshot, joined.peer).expect("open replica");
    (joined, replica)
}

async fn head(c: &Collab, owner: &AuthenticatedUser, document: &DocumentId) -> Projection {
    c.documents
        .project(owner, document, None, &trace())
        .await
        .expect("project head")
        .1
}

fn block_ids(doc: &LiveDocument) -> Vec<DocumentNodeId> {
    doc.blocks.iter().map(|block| block.id.clone()).collect()
}

fn outline_ids(projection: &Projection) -> Vec<DocumentNodeId> {
    projection
        .root
        .iter()
        .find(|node| {
            node.attrs
                .get(MODEL_BLOCKS_ATTR)
                .is_some_and(|flag| flag == "true")
        })
        .expect("a Markdown block outline")
        .children
        .iter()
        .map(|node| node.id.clone())
        .collect()
}

fn assert_named_alike(doc: &LiveDocument, projection: &Projection, view: &str) {
    for block in &doc.blocks {
        let node = projection
            .find(&block.id)
            .unwrap_or_else(|| panic!("{view} names no node {}", block.id));
        assert_eq!(
            node.text.as_deref().unwrap_or_default(),
            block.text(),
            "{view} holds other text under {}",
            block.id
        );
    }
}

#[tokio::test]
async fn a_markdown_block_keeps_one_id_across_the_join_the_reads_and_a_checkpoint() {
    let c = live_collab().await;
    let owner = person("anchor-views-md");
    let document = markdown_document(&c, &owner, MARKDOWN).await;
    let (joined, mut replica) = join(&c, &owner, &document).await;
    let seeded_doc = replica.read_document();
    let ids = block_ids(&seeded_doc);
    assert_eq!(ids.len(), 4);
    assert!(
        ids.iter().all(|id| !id.as_str().starts_with("block[")),
        "{ids:?}"
    );

    let base = head(&c, &owner, &document).await;
    assert_named_alike(&seeded_doc, &base, "the head revision");
    assert_eq!(outline_ids(&base), ids);
    let open = live(&c, &owner, &document).await;
    assert_named_alike(&seeded_doc, &open, "the live read");
    assert_eq!(outline_ids(&open), ids);

    let paragraph = seeded_doc.blocks[1].id.clone();
    let comment = c
        .documents
        .create_comment(
            &owner,
            CommentRequest {
                document: document.clone(),
                anchor: Some(CommentAnchor {
                    node: paragraph.clone(),
                    find: Some("First".to_owned()),
                    nth: None,
                    cells: None,
                }),
                range: None,
                body: "anchored".to_owned(),
                mentions: Vec::new(),
                mention_options: Vec::new(),
                parent_id: None,
            },
            &trace(),
        )
        .await
        .expect("comment on the block");

    replica
        .insert_text(&paragraph, 0, "Edited: ")
        .expect("edit the block");
    let update = replica
        .take_update()
        .expect("take update")
        .expect("an update");
    c.collab
        .apply(
            &owner,
            ApplyRequest {
                document_id: document.clone(),
                session_id: joined.session_id.clone(),
                version: Some(replica.version()),
                update,
            },
            &trace(),
        )
        .await
        .expect("apply the edit");
    let edited = replica.read_document();
    assert_eq!(block_ids(&edited), ids);
    let open = live(&c, &owner, &document).await;
    assert_named_alike(&edited, &open, "the live read after the edit");
    assert_eq!(outline_ids(&open), ids);

    let left = c
        .collab
        .leave(&owner, &document, &joined.session_id, &trace())
        .await
        .expect("leave");
    assert!(
        matches!(left.checkpoint, Checkpoint::Committed(_)),
        "{:?}",
        left.checkpoint
    );
    let landed = head(&c, &owner, &document).await;
    assert_named_alike(&edited, &landed, "the checkpointed head");
    assert_eq!(outline_ids(&landed), ids);

    let comments = c
        .documents
        .comments(&owner, &document, &trace())
        .await
        .expect("comments");
    let held = comments
        .iter()
        .find(|listed| listed.id == comment.id)
        .expect("the comment is listed");
    assert_eq!(held.anchor.node, paragraph);
    assert_eq!(held.anchor.find.as_deref(), Some("First"));
}

#[tokio::test]
async fn the_blocks_around_html_blocks_keep_their_own_text_and_ids_across_the_views() {
    let c = live_collab().await;
    let owner = person("anchor-views-html");
    let document = markdown_document(&c, &owner, WITH_HTML).await;
    let (_, replica) = join(&c, &owner, &document).await;
    let seeded_doc = replica.read_document();
    let ids = block_ids(&seeded_doc);
    assert_eq!(ids.len(), 6, "three HTML blocks and three text blocks");
    let texts: Vec<String> = seeded_doc.blocks.iter().map(|block| block.text()).collect();
    assert_eq!(texts[1], "Plan");
    assert_eq!(texts[2], "First paragraph.");
    assert_eq!(texts[5], "Last.");
    let base = head(&c, &owner, &document).await;
    assert_named_alike(&seeded_doc, &base, "the head revision");
    assert_eq!(outline_ids(&base), ids);
    let open = live(&c, &owner, &document).await;
    assert_named_alike(&seeded_doc, &open, "the live read");
    assert_eq!(outline_ids(&open), ids);
}

#[tokio::test]
async fn a_rich_block_keeps_one_id_across_the_join_and_the_reads() {
    let c = live_collab().await;
    let owner = person("anchor-views-rich");
    let document = seeded(&c, &owner).await;
    let (_, replica) = join(&c, &owner, &document).await;
    let seeded_doc = replica.read_document();
    assert!(!seeded_doc.blocks.is_empty());
    let open = live(&c, &owner, &document).await;
    for block in &seeded_doc.blocks {
        assert!(
            open.find(&block.id).is_some(),
            "the live read names no node {}",
            block.id
        );
    }
}
