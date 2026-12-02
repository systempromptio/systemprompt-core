use systemprompt_drive::collab::rich::{
    LiveBlockKind, LiveMark, LiveMarkKey, LiveMention, OpaqueLabel,
};
use systemprompt_drive::collab::{LiveModelError, LiveReplica};
use systemprompt_identifiers::{DocumentNodeId, UserId};

use crate::collab_support::{exchange, seeded};

fn one_paragraph(text: &str) -> (LiveReplica, LiveReplica, DocumentNodeId) {
    let mut id = None;
    let (a, b) = seeded(|origin| {
        let block = origin
            .insert_block(None, &LiveBlockKind::Paragraph)
            .unwrap();
        origin.insert_text(&block, 0, text).unwrap();
        id = Some(block);
    });
    (a, b, id.unwrap())
}

#[test]
fn a_typed_paragraph_reads_back_as_one_plain_run() {
    let (a, _, id) = one_paragraph("Hello");
    let doc = a.read_document();
    assert_eq!(doc.blocks.len(), 1);
    assert_eq!(doc.blocks[0].id, id);
    assert_eq!(doc.blocks[0].kind, LiveBlockKind::Paragraph);
    assert_eq!(doc.blocks[0].text(), "Hello");
    assert_eq!(doc.blocks[0].runs.len(), 1);
}

#[test]
fn a_toggled_mark_splits_the_runs_and_toggles_off_again() {
    let (mut a, _, id) = one_paragraph("Hello world");
    assert!(a.toggle_mark(&id, 0..5, &LiveMark::Bold).unwrap());
    let block = a.read_block(&id).unwrap();
    assert_eq!(block.runs.len(), 2);
    assert!(block.runs[0].marks.bold);
    assert_eq!(block.runs[0].text, "Hello");
    assert!(!a.toggle_mark(&id, 0..5, &LiveMark::Bold).unwrap());
    assert_eq!(a.read_block(&id).unwrap().runs.len(), 1);
}

#[test]
fn a_valued_mark_carries_its_value_and_clears_by_key() {
    let (mut a, _, id) = one_paragraph("see the site");
    a.set_mark(
        &id,
        8..12,
        &LiveMark::Link("https://example.com".to_owned()),
    )
    .unwrap();
    let block = a.read_block(&id).unwrap();
    assert_eq!(
        block.runs[1].marks.link.as_deref(),
        Some("https://example.com")
    );
    a.clear_mark(&id, 0..12, LiveMarkKey::Link).unwrap();
    assert!(
        a.read_block(&id)
            .unwrap()
            .runs
            .iter()
            .all(|run| run.marks.link.is_none())
    );
}

#[test]
fn a_split_moves_the_tail_with_its_marks_and_a_join_puts_it_back() {
    let (mut a, _, id) = one_paragraph("Hello world");
    a.set_mark(&id, 6..11, &LiveMark::Italic).unwrap();
    let tail = a.split_block(&id, 5).unwrap();
    let doc = a.read_document();
    assert_eq!(doc.blocks.len(), 2);
    assert_eq!(doc.blocks[0].text(), "Hello");
    assert_eq!(doc.blocks[1].id, tail);
    assert_eq!(doc.blocks[1].text(), " world");
    assert!(
        doc.blocks[1]
            .runs
            .iter()
            .any(|run| run.marks.italic && run.text == "world")
    );
    let (joined, offset) = a.join_with_previous(&tail).unwrap();
    assert_eq!((joined, offset), (id.clone(), 5));
    let block = a.read_block(&id).unwrap();
    assert_eq!(block.text(), "Hello world");
    assert!(
        block
            .runs
            .iter()
            .any(|run| run.marks.italic && run.text == "world")
    );
}

#[test]
fn a_heading_split_at_its_end_continues_as_a_paragraph() {
    let (mut a, _, id) = one_paragraph("Title");
    a.set_block_kind(&id, &LiveBlockKind::Heading { level: 2 })
        .unwrap();
    let next = a.split_block(&id, 5).unwrap();
    assert_eq!(
        a.read_block(&id).unwrap().kind,
        LiveBlockKind::Heading { level: 2 }
    );
    assert_eq!(a.read_block(&next).unwrap().kind, LiveBlockKind::Paragraph);
}

#[test]
fn a_list_item_indents_within_its_levels() {
    let (mut a, _, id) = one_paragraph("point");
    let item = LiveBlockKind::ListItem {
        level: 1,
        ordered: false,
        checked: None,
    };
    a.set_block_kind(&id, &item).unwrap();
    assert_eq!(a.indent_list(&id, 1).unwrap(), 2);
    assert_eq!(a.indent_list(&id, -5).unwrap(), 1);
    let other = a.insert_block(Some(&id), &LiveBlockKind::Quote).unwrap();
    assert!(matches!(
        a.indent_list(&other, 1),
        Err(LiveModelError::NotList { .. })
    ));
}

#[test]
fn a_mention_is_written_as_core_token() {
    let (mut a, _, id) = one_paragraph("hi ");
    let mention = LiveMention {
        user_id: UserId::new("user-1"),
        label: "Ada [Lovelace]".to_owned(),
    };
    let len = a.insert_mention(&id, 3, &mention).unwrap();
    let text = a.read_block(&id).unwrap().text();
    assert_eq!(text, "hi @[Ada  Lovelace](user:user-1)");
    assert_eq!(len, text.chars().count() - 3);
}

#[test]
fn positions_past_the_end_are_refused() {
    let (mut a, _, id) = one_paragraph("abc");
    assert!(matches!(
        a.insert_text(&id, 4, "x"),
        Err(LiveModelError::Range { .. })
    ));
    assert!(matches!(
        a.delete_text(&id, 1..9),
        Err(LiveModelError::Range { .. })
    ));
}

#[test]
fn concurrent_typing_in_one_block_converges() {
    let (mut a, mut b, id) = one_paragraph("ac");
    a.insert_text(&id, 1, "b").unwrap();
    b.insert_text(&id, 2, "d").unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_document(), b.read_document());
    assert_eq!(a.read_block(&id).unwrap().text(), "abcd");
}

#[test]
fn concurrent_marks_deletes_and_kinds_converge() {
    let (mut a, mut b, id) = one_paragraph("Hello world");
    a.set_mark(&id, 0..5, &LiveMark::Bold).unwrap();
    b.delete_text(&id, 5..11).unwrap();
    b.set_block_kind(&id, &LiveBlockKind::Quote).unwrap();
    exchange(&mut a, &mut b);
    let doc = a.read_document();
    assert_eq!(doc, b.read_document());
    assert_eq!(doc.blocks[0].kind, LiveBlockKind::Quote);
    assert_eq!(doc.blocks[0].text(), "Hello");
    assert!(doc.blocks[0].runs[0].marks.bold);
}

#[test]
fn concurrent_splits_and_inserts_converge_with_unique_ids() {
    let (mut a, mut b, id) = one_paragraph("one two");
    a.split_block(&id, 3).unwrap();
    b.insert_block(Some(&id), &LiveBlockKind::Divider).unwrap();
    exchange(&mut a, &mut b);
    let doc = a.read_document();
    assert_eq!(doc, b.read_document());
    let mut ids: Vec<_> = doc.blocks.iter().map(|block| block.id.clone()).collect();
    ids.dedup();
    assert_eq!(ids.len(), 3);
}

#[test]
fn a_remote_keystroke_names_only_its_block_and_a_new_block_the_structure() {
    let (mut a, mut b, id) = one_paragraph("abc");
    a.insert_text(&id, 3, "d").unwrap();
    let update = a.take_update().unwrap().unwrap();
    let changes = b.apply_update(&update).unwrap();
    assert!(!changes.structure);
    assert_eq!(changes.touched, vec![id.clone()]);
    a.insert_block(Some(&id), &LiveBlockKind::Paragraph)
        .unwrap();
    let update = a.take_update().unwrap().unwrap();
    assert!(b.apply_update(&update).unwrap().structure);
    assert!(a.take_update().unwrap().is_none());
}

#[test]
fn a_table_reads_as_rows_and_cells_and_converges_on_row_and_column_edits() {
    let mut table = None;
    let (mut a, mut b) = seeded(|origin| {
        table = Some(origin.insert_table(None, 2, 2).unwrap());
    });
    let table = table.unwrap();
    let read = a.read_document().blocks[0].table.clone().unwrap();
    assert_eq!(read.rows.len(), 2);
    assert_eq!(read.rows[0].cells.len(), 2);
    let cell_block = read.rows[0].cells[0].blocks[0].id.clone();
    a.insert_text(&cell_block, 0, "A1").unwrap();
    a.insert_table_row(&table, 2).unwrap();
    b.insert_table_column(&table, 0).unwrap();
    exchange(&mut a, &mut b);
    let doc = a.read_document();
    assert_eq!(doc, b.read_document());
    let read = doc.blocks[0].table.clone().unwrap();
    assert_eq!(read.rows.len(), 3);
    assert_eq!(read.rows[0].cells.len(), 3);
    assert_eq!(read.rows[0].cells[1].blocks[0].text(), "A1");
    let row = read.rows[1].id.clone();
    a.delete_table_row(&table, &row).unwrap();
    a.delete_table_column(&table, 0).unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_document(), b.read_document());
    assert_eq!(
        a.read_document().blocks[0]
            .table
            .clone()
            .unwrap()
            .rows
            .len(),
        2
    );
}

#[test]
fn a_server_image_reads_as_opaque_and_is_never_edited_or_removed() {
    let doc = loro::LoroDoc::new();
    let blocks = doc.get_movable_list("blocks");
    let map = blocks.insert_container(0, loro::LoroMap::new()).unwrap();
    map.insert("id", "img").unwrap();
    map.insert("kind", r#"{"type":"image","blob":"b1","alt":"Cat"}"#)
        .unwrap();
    map.insert_container("text", loro::LoroText::new()).unwrap();
    doc.commit();
    let mut a = LiveReplica::open(&doc.export(loro::ExportMode::Snapshot).unwrap(), 3).unwrap();
    let id = DocumentNodeId::try_new("img").unwrap();
    let block = a.read_block(&id).unwrap();
    let LiveBlockKind::Opaque(opaque) = block.kind else {
        panic!("an image is opaque");
    };
    assert_eq!(
        opaque.label,
        OpaqueLabel::Image {
            alt: Some("Cat".to_owned()),
            blob: Some("b1".to_owned())
        }
    );
    assert_eq!(
        opaque.kind_json,
        r#"{"type":"image","blob":"b1","alt":"Cat"}"#
    );
    assert!(matches!(
        a.delete_block(&id),
        Err(LiveModelError::Opaque { .. })
    ));
    assert!(matches!(
        a.insert_text(&id, 0, "x"),
        Err(LiveModelError::NotText { .. })
    ));
}

#[test]
fn a_server_spelled_kind_reads_with_its_attributes() {
    let doc = loro::LoroDoc::new();
    let blocks = doc.get_movable_list("blocks");
    let map = blocks.insert_container(0, loro::LoroMap::new()).unwrap();
    map.insert("id", "li").unwrap();
    map.insert(
        "kind",
        r#"{"type":"list_item","level":0,"ordered":true,"checked":false}"#,
    )
    .unwrap();
    let text = map.insert_container("text", loro::LoroText::new()).unwrap();
    text.insert(0, "task").unwrap();
    doc.commit();
    let a = LiveReplica::open(&doc.export(loro::ExportMode::Snapshot).unwrap(), 3).unwrap();
    let block = &a.read_document().blocks[0];
    assert_eq!(
        block.kind,
        LiveBlockKind::ListItem {
            level: 0,
            ordered: true,
            checked: Some(false)
        }
    );
    assert_eq!(block.text(), "task");
}

#[test]
fn a_cursor_token_follows_its_position_through_remote_edits() {
    let (mut a, mut b, id) = one_paragraph("world");
    let token = a.cursor_token(&id, 2).unwrap();
    b.insert_text(&id, 0, "hello ").unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.cursor_offset(&token), Some(8));
}
