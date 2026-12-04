//! [`ProposalReview`]: one proposal as tracked changes, built from the blocks
//! the instance says it touches against its base.
//!
//! Each touched block becomes the screens' diff lines: its text before as
//! removed lines and its text after as added lines, a changed block both.
//! The lines carry no numbers: a block is addressed by its node, not by a
//! line of a file.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentNodeId;
use systemprompt_models::documents::client::{
    DriveProposal, DriveProposalChange, DriveProposalDetail, ProposalChangeKind,
};
use systemprompt_models::session::diff::{DiffLine, LineKind, Stat};

/// One block a proposal touches, as diff lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewChange {
    pub node: DocumentNodeId,
    pub kind: ProposalChangeKind,
    pub lines: Vec<DiffLine>,
}

/// What the working pane draws for one proposal: the proposal, its changes
/// block by block, and the added and removed line counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalReview {
    pub proposal: DriveProposal,
    pub changes: Vec<ReviewChange>,
    pub stat: Stat,
}

impl ProposalReview {
    #[must_use]
    pub fn of(detail: DriveProposalDetail) -> Self {
        let changes: Vec<ReviewChange> = detail.changes.into_iter().map(review_change).collect();
        let stat = changes.iter().flat_map(|change| change.lines.iter()).fold(
            Stat::default(),
            |stat, line| match line.kind {
                LineKind::Added => Stat {
                    added: stat.added + 1,
                    ..stat
                },
                LineKind::Removed => Stat {
                    removed: stat.removed + 1,
                    ..stat
                },
                LineKind::Context | LineKind::NoNewline => stat,
            },
        );
        Self {
            proposal: detail.proposal,
            changes,
            stat,
        }
    }
}

fn review_change(change: DriveProposalChange) -> ReviewChange {
    let DriveProposalChange {
        node,
        kind,
        before,
        after,
    } = change;
    let mut lines = Vec::new();
    if let Some(before) = before {
        lines.extend(block_lines(&before, LineKind::Removed));
    }
    if let Some(after) = after {
        lines.extend(block_lines(&after, LineKind::Added));
    }
    ReviewChange { node, kind, lines }
}

fn block_lines(text: &str, kind: LineKind) -> impl Iterator<Item = DiffLine> + '_ {
    text.split('\n').map(move |line| DiffLine {
        kind,
        old_line: None,
        new_line: None,
        text: line.to_owned(),
    })
}
