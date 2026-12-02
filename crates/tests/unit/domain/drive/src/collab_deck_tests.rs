use systemprompt_drive::collab::LiveReplica;
use systemprompt_drive::collab::deck::{LiveShapeKind, ShapeFrame};
use systemprompt_identifiers::DocumentNodeId;

use crate::collab_support::{exchange, seeded};

fn one_slide() -> (LiveReplica, LiveReplica, DocumentNodeId) {
    let mut id = None;
    let (a, b) = seeded(|origin| id = Some(origin.insert_slide(0, "Title", "Point").unwrap()));
    (a, b, id.unwrap())
}

#[test]
fn a_new_slide_holds_a_title_and_a_body_with_the_given_words() {
    let (a, _, slide) = one_slide();
    let deck = a.read_deck();
    assert_eq!(deck.len(), 1);
    assert_eq!(deck[0].id, slide);
    assert_eq!(deck[0].layout.as_deref(), Some("titleAndContent"));
    let kinds: Vec<_> = deck[0]
        .shapes
        .iter()
        .map(|shape| shape.kind.clone())
        .collect();
    assert_eq!(kinds, vec![LiveShapeKind::Title, LiveShapeKind::Body]);
    assert_eq!(deck[0].shapes[0].paragraphs[0].text(), "Title");
    assert_eq!(deck[0].shapes[1].frame.y, 1_825_625);
}

#[test]
fn shape_text_is_edited_with_the_text_writes_and_converges() {
    let (mut a, mut b, _) = one_slide();
    let paragraph = a.read_deck()[0].shapes[0].paragraphs[0].id.clone();
    a.insert_text(&paragraph, 5, " one").unwrap();
    b.insert_text(&paragraph, 0, "The ").unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_deck(), b.read_deck());
    assert_eq!(
        a.read_deck()[0].shapes[0].paragraphs[0].text(),
        "The Title one"
    );
}

#[test]
fn a_move_and_a_resize_of_one_shape_both_land() {
    let (mut a, mut b, _) = one_slide();
    let shape = a.read_deck()[0].shapes[1].id.clone();
    let held = a.read_deck()[0].shapes[1].frame;
    a.set_frame(&shape, ShapeFrame { x: 10, ..held }).unwrap();
    b.set_frame(&shape, ShapeFrame { w: 20, ..held }).unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_deck(), b.read_deck());
    let frame = a.read_deck()[0].shapes[1].frame;
    assert_eq!((frame.x, frame.w), (10, 20));
}

#[test]
fn slides_duplicate_move_and_delete_and_converge() {
    let (mut a, mut b, slide) = one_slide();
    let copy = a.duplicate_slide(&slide).unwrap();
    let image = b
        .insert_image(
            &slide,
            "abc",
            ShapeFrame {
                x: 1,
                y: 2,
                w: 3,
                h: 4,
            },
        )
        .unwrap();
    b.insert_text_box(&slide, "Note").unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_deck(), b.read_deck());
    let deck = a.read_deck();
    assert_eq!(deck[1].id, copy);
    assert_eq!(deck[1].shapes[0].paragraphs[0].text(), "Title");
    let picture = deck[0]
        .shapes
        .iter()
        .find(|shape| shape.id == image)
        .unwrap();
    assert_eq!(picture.src.as_deref(), Some("abc"));
    a.move_slide(&copy, 0).unwrap();
    b.delete_shape(&image).unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_deck(), b.read_deck());
    assert_eq!(a.read_deck()[0].id, copy);
    a.delete_slide(&copy).unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(b.read_deck().len(), 1);
}
