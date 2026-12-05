use systemprompt_drive::collab::LiveReplica;
use systemprompt_drive::collab::markdown::write;
use systemprompt_drive::collab::rich::LiveBlockKind;
use systemprompt_drive::collab::session::{
    CollabAccess, CollabEffect, CollabEvent, CollabJoinAnswer, CollabMode, CollabPushRefusal,
    CollabSession, FLUSH_MS,
};
use systemprompt_identifiers::{DocumentEditSessionId, DocumentNodeId};

use crate::collab_support::{exchange, seeded};

fn paragraph(text: &str) -> (LiveReplica, LiveReplica, DocumentNodeId) {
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

fn bytes(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(at, _)| at)
}

fn written_line(replica: &LiveReplica) -> String {
    write(&replica.read_document())
        .unwrap()
        .trim_end_matches('\n')
        .to_owned()
}

#[test]
fn an_insert_before_the_anchor_shifts_it_in_every_replica() {
    let (mut a, mut b, id) = paragraph("hello world");
    let token = a.cursor_token(&id, 6).unwrap();
    a.insert_text(&id, 0, "Oh, ").unwrap();
    assert_eq!(a.cursor_offset(&token), Some(10));
    exchange(&mut a, &mut b);
    assert_eq!(b.cursor_offset(&token), Some(10));
    let fresh = LiveReplica::open(&a.snapshot().unwrap(), 3).unwrap();
    assert_eq!(fresh.cursor_offset(&token), Some(10));
    let line = written_line(&fresh);
    assert_eq!(&line[bytes(&line, 10)..], "world");
}

#[test]
fn an_insert_after_the_anchor_leaves_it_in_place() {
    let (mut a, mut b, id) = paragraph("hello world");
    let token = a.cursor_token(&id, 6).unwrap();
    a.insert_text(&id, 8, "XY").unwrap();
    assert_eq!(a.cursor_offset(&token), Some(6));
    exchange(&mut a, &mut b);
    assert_eq!(b.cursor_offset(&token), Some(6));
    let line = written_line(&b);
    assert_eq!(&line[..bytes(&line, 6)], "hello ");
}

#[test]
fn an_insert_inside_a_selection_keeps_the_anchor_and_moves_the_head() {
    let (a, _, id) = paragraph("hello world");
    let anchor = a.cursor_token(&id, 2).unwrap();
    let head = a.cursor_token(&id, 9).unwrap();
    a.insert_text(&id, 5, "!!!").unwrap();
    assert_eq!(a.cursor_offset(&anchor), Some(2));
    assert_eq!(a.cursor_offset(&head), Some(12));
}

#[test]
fn deleting_the_anchored_range_collapses_both_ends_to_its_start() {
    let (mut a, mut b, id) = paragraph("hello brave world");
    let anchor = a.cursor_token(&id, 6).unwrap();
    let head = a.cursor_token(&id, 12).unwrap();
    a.delete_text(&id, 6..12).unwrap();
    assert_eq!(a.cursor_offset(&anchor), Some(6));
    assert_eq!(a.cursor_offset(&head), Some(6));
    exchange(&mut a, &mut b);
    assert_eq!(b.cursor_offset(&anchor), Some(6));
    assert_eq!(b.cursor_offset(&head), Some(6));
}

#[test]
fn deleting_the_anchored_block_leaves_no_block_to_resolve_its_token_in() {
    let (mut a, mut b, id) = paragraph("hello world");
    let token = a.cursor_token(&id, 3).unwrap();
    let other = a
        .insert_block(Some(&id), &LiveBlockKind::Paragraph)
        .unwrap();
    a.insert_text(&other, 0, "another block").unwrap();
    a.delete_block(&id).unwrap();
    exchange(&mut a, &mut b);
    for replica in [&a, &b] {
        assert!(replica.read_block(&id).is_none());
        assert!(replica.cursor_token(&id, 0).is_none());
        assert_eq!(replica.cursor_offset(&token), Some(3));
    }
}

#[test]
fn concurrent_edits_on_both_sides_of_the_anchor_converge() {
    let (mut a, mut b, id) = paragraph("hello world");
    let token = a.cursor_token(&id, 6).unwrap();
    a.insert_text(&id, 0, "Oh, ").unwrap();
    b.insert_text(&id, 11, "!").unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_document(), b.read_document());
    assert_eq!(a.cursor_offset(&token), Some(10));
    assert_eq!(b.cursor_offset(&token), Some(10));
    assert_eq!(written_line(&a), "Oh, hello world!");
}

#[test]
fn a_non_ascii_anchor_counts_scalars_in_the_replica_and_bytes_in_the_line() {
    let lead = "naïve 東京 🙂 ";
    let (a, _, id) = paragraph(&format!("{lead}tail"));
    let token = a.cursor_token(&id, 11).unwrap();
    assert_eq!(a.cursor_offset(&token), Some(11));
    let line = written_line(&a);
    assert_eq!(bytes(&line, 11), lead.len());
    assert_eq!(&line[bytes(&line, 11)..], "tail");
}

#[test]
fn a_crlf_in_a_block_keeps_its_anchor_and_its_text() {
    let (a, _, id) = paragraph("a\r\nb");
    let token = a.cursor_token(&id, 3).unwrap();
    a.insert_text(&id, 0, "x").unwrap();
    assert_eq!(a.cursor_offset(&token), Some(4));
    assert_eq!(a.read_block(&id).unwrap().text(), "xa\r\nb");
}

#[test]
fn the_carried_update_replayed_after_a_fresh_join_keeps_the_anchor() {
    let (mut a, _, id) = paragraph("hello world");
    let token = a.cursor_token(&id, 6).unwrap();
    let held = a.snapshot().unwrap();
    a.insert_text(&id, 0, "Oh, ").unwrap();
    let update = a.take_update().unwrap().unwrap();
    let session = DocumentEditSessionId::new("00000000-0000-4000-8000-000000000001");
    let joined = |seq| {
        CollabEvent::Joined(CollabJoinAnswer {
            session: session.clone(),
            seq,
            level: CollabAccess::Edit,
        })
    };
    let mut s = CollabSession::new(CollabMode::Edit, 3);
    s.apply(0, CollabEvent::Start);
    s.apply(1, joined(1));
    s.apply(2, CollabEvent::Local(update.clone()));
    let pushed = s.apply(2 + FLUSH_MS, CollabEvent::Tick);
    assert!(
        pushed
            .iter()
            .any(|effect| matches!(effect, CollabEffect::Push { .. }))
    );
    let rejoin = s.apply(
        3 + FLUSH_MS,
        CollabEvent::PushRefused(CollabPushRefusal::Rejoin),
    );
    assert_eq!(rejoin, vec![CollabEffect::Join(CollabMode::Edit)]);
    let carry = s
        .apply(4 + FLUSH_MS, joined(2))
        .into_iter()
        .find_map(|effect| match effect {
            CollabEffect::Reset { carry } => Some(carry),
            _ => None,
        })
        .unwrap();
    assert_eq!(carry, vec![update]);
    let replayed = LiveReplica::open(&held, 9).unwrap();
    assert_eq!(replayed.cursor_offset(&token), Some(6));
    for carried in &carry {
        replayed.apply_update(carried).unwrap();
    }
    assert_eq!(replayed.cursor_offset(&token), Some(10));
    assert_eq!(written_line(&replayed), "Oh, hello world");
}
