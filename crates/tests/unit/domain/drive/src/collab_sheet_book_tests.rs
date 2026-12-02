use systemprompt_drive::collab::LiveReplica;
use systemprompt_drive::collab::sheet::LiveCellWrite;
use systemprompt_identifiers::DocumentNodeId;

use crate::collab_support::{exchange, seeded};

fn two_sheets() -> (LiveReplica, LiveReplica, DocumentNodeId, DocumentNodeId) {
    let mut ids = Vec::new();
    let (a, b) = seeded(|origin| {
        ids.push(origin.add_sheet("One").unwrap());
        ids.push(origin.add_sheet("Two").unwrap());
    });
    (a, b, ids[0].clone(), ids[1].clone())
}

fn names(replica: &LiveReplica) -> Vec<Option<String>> {
    replica.read_sheets().into_iter().map(|s| s.name).collect()
}

#[test]
fn a_format_lands_beside_a_concurrent_input_on_the_same_cell() {
    let (mut a, mut b, one, _) = two_sheets();
    a.set_cell_format(&one, &[(1, 1)], Some("0.00%")).unwrap();
    b.write_cells(
        &one,
        &[LiveCellWrite {
            row: 1,
            col: 1,
            value: "0.5".to_owned(),
        }],
    )
    .unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_sheets(), b.read_sheets());
    let cell = &a.read_sheets()[0].cells[&(1, 1)];
    assert_eq!(cell.input, "0.5");
    assert_eq!(cell.fmt.as_deref(), Some("0.00%"));
}

#[test]
fn a_format_on_an_empty_cell_is_read_and_clearing_it_drops_the_cell() {
    let (mut a, mut b, one, _) = two_sheets();
    a.set_cell_format(&one, &[(0, 0), (0, 1)], Some("#,##0.00"))
        .unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(b.read_sheets()[0].cells.len(), 2);
    b.set_cell_format(&one, &[(0, 0)], None).unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_sheets(), b.read_sheets());
    let cells = &a.read_sheets()[0].cells;
    assert!(!cells.contains_key(&(0, 0)));
    assert_eq!(cells[&(0, 1)].fmt.as_deref(), Some("#,##0.00"));
}

#[test]
fn a_moved_sheet_converges_with_a_rename_made_elsewhere() {
    let (mut a, mut b, one, two) = two_sheets();
    a.move_sheet(&two, 0).unwrap();
    b.rename_sheet(&one, "First").unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_sheets(), b.read_sheets());
    assert_eq!(
        names(&a),
        vec![Some("Two".to_owned()), Some("First".to_owned())]
    );
}

#[test]
fn a_deleted_sheet_is_gone_on_both_and_an_unknown_one_is_refused() {
    let (mut a, mut b, one, two) = two_sheets();
    a.delete_sheet(&one).unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(names(&b), vec![Some("Two".to_owned())]);
    assert!(b.delete_sheet(&one).is_err());
    assert!(b.move_sheet(&one, 0).is_err());
    assert_eq!(b.read_sheets()[0].id, two);
}
