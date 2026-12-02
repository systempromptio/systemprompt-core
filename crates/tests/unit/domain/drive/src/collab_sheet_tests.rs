use systemprompt_drive::collab::LiveReplica;
use systemprompt_drive::collab::sheet::{LiveCellWrite, SheetAxis};
use systemprompt_identifiers::DocumentNodeId;

use crate::collab_support::{exchange, seeded};

fn write(row: usize, col: usize, value: &str) -> LiveCellWrite {
    LiveCellWrite {
        row,
        col,
        value: value.to_owned(),
    }
}

fn one_sheet() -> (LiveReplica, LiveReplica, DocumentNodeId) {
    let mut id = None;
    let (a, b) = seeded(|origin| id = Some(origin.add_sheet("Sheet1").unwrap()));
    (a, b, id.unwrap())
}

#[test]
fn a_cell_past_the_grid_grows_both_axes_with_derived_ids() {
    let (mut a, _, sheet) = one_sheet();
    a.write_cells(&sheet, &[write(2, 1, "=1+1")]).unwrap();
    let read = &a.read_sheets()[0];
    assert_eq!(read.name.as_deref(), Some("Sheet1"));
    assert_eq!(read.rows.len(), 3);
    assert_eq!(read.cols.len(), 2);
    assert_eq!(read.rows[2], format!("{}.r2", sheet.as_str()));
    assert_eq!(read.cols[1], format!("{}.c1", sheet.as_str()));
    assert_eq!(read.cells[&(2, 1)].input, "=1+1");
}

#[test]
fn two_replicas_growing_the_same_axis_converge_on_the_same_cells() {
    let (mut a, mut b, sheet) = one_sheet();
    a.write_cells(&sheet, &[write(4, 0, "a")]).unwrap();
    b.write_cells(&sheet, &[write(4, 1, "b")]).unwrap();
    exchange(&mut a, &mut b);
    assert_eq!(a.read_sheets(), b.read_sheets());
    let read = &a.read_sheets()[0];
    assert_eq!(read.rows.len(), 5);
    assert_eq!(read.cells[&(4, 0)].input, "a");
    assert_eq!(read.cells[&(4, 1)].input, "b");
}

#[test]
fn an_empty_value_clears_and_a_style_is_kept_beside_the_input() {
    let (mut a, mut b, sheet) = one_sheet();
    a.write_cells(&sheet, &[write(0, 0, "x"), write(0, 1, "y")])
        .unwrap();
    exchange(&mut a, &mut b);
    a.write_cells(&sheet, &[write(0, 1, "")]).unwrap();
    b.set_cell_style(&sheet, 0, 0, Some(r#"{"font":{"b":true}}"#))
        .unwrap();
    exchange(&mut a, &mut b);
    let read = &a.read_sheets()[0];
    assert_eq!(a.read_sheets(), b.read_sheets());
    assert!(!read.cells.contains_key(&(0, 1)));
    assert_eq!(
        read.cells[&(0, 0)].style.as_deref(),
        Some(r#"{"font":{"b":true}}"#)
    );
    assert_eq!(read.cells[&(0, 0)].input, "x");
}

#[test]
fn an_inserted_row_moves_later_cells_and_a_deleted_one_drops_its_cells() {
    let (mut a, mut b, sheet) = one_sheet();
    a.write_cells(&sheet, &[write(0, 0, "top"), write(1, 0, "next")])
        .unwrap();
    exchange(&mut a, &mut b);
    a.insert_sheet_line(&sheet, SheetAxis::Rows, 1).unwrap();
    b.write_cells(&sheet, &[write(0, 0, "TOP")]).unwrap();
    exchange(&mut a, &mut b);
    let read = &a.read_sheets()[0];
    assert_eq!(a.read_sheets(), b.read_sheets());
    assert_eq!(read.cells[&(0, 0)].input, "TOP");
    assert_eq!(read.cells[&(2, 0)].input, "next");
    a.delete_sheet_line(&sheet, SheetAxis::Rows, 0).unwrap();
    exchange(&mut a, &mut b);
    let read = &b.read_sheets()[0];
    assert_eq!(read.cells[&(1, 0)].input, "next");
    assert_eq!(read.cells.len(), 1);
}

#[test]
fn a_rename_and_a_second_sheet_converge() {
    let (mut a, mut b, sheet) = one_sheet();
    a.rename_sheet(&sheet, "Budget").unwrap();
    b.add_sheet("Notes").unwrap();
    exchange(&mut a, &mut b);
    let names: Vec<_> = a.read_sheets().into_iter().map(|s| s.name).collect();
    assert_eq!(
        names,
        vec![Some("Budget".to_owned()), Some("Notes".to_owned())]
    );
    assert_eq!(a.read_sheets(), b.read_sheets());
}
