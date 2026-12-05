//! The brain handle cell the fact-notice visibility reads: before the kernel
//! binds it the cell reads `Unbound`, which the visibility answers with an
//! error (the notice is withheld, not closed), never as a disabled brain.

use systemprompt_brain::notice_visibility::{BrainCellState, BrainHandleCell};
use systemprompt_extension::LateCell;

#[test]
fn a_cell_the_kernel_has_not_bound_reads_unbound() {
    let (cell, _binder) = <BrainHandleCell as LateCell>::unbound();
    assert!(matches!(cell.state(), BrainCellState::Unbound));
}
