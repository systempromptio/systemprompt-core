//! The caller's documents, one document, and its proposals.
//!
//! Documents: the caller's documents, matched by name, inside a folder and
//! page by page ([`DocumentList`]), one document with its body and its
//! comment thread ([`Document`]), and one document's proposals with one opened
//! as tracked changes, accepted or rejected and kept current from the
//! document's live channel ([`DocumentProposals`]).
//!
//! A comment is resolved or reopened once while its change is in flight
//! (`settling`); the instance's answer replaces it in the thread, and a
//! change that fails is `settle_fault`.
//!
//! Both name the people they show (owners, the head revision's author,
//! comment authors) through the Drive's people lookup, asking only for ids not
//! already named; a person the instance does not name stays an id. A lookup
//! that fails leaves the listing or document shown and is `people_fault`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod document;
mod list;
mod live;
mod proposals;
mod review;

use systemprompt_identifiers::UserId;
use systemprompt_models::documents::client::DrivePerson;

use crate::client::core::{ClientContext, Fault};

pub use document::{
    BodyNode, CommentChange, CommentChangeFault, Document, DocumentAction, DocumentBody,
    DocumentState,
};
pub use list::{DocumentList, DocumentListAction, DocumentListState};
pub use proposals::{
    DocumentProposals, DocumentProposalsAction, DocumentProposalsState, ProposalDecision,
};
pub use review::{ProposalReview, ReviewChange};

pub(super) async fn name<'a>(
    context: &ClientContext,
    held: &[DrivePerson],
    shown: impl Iterator<Item = &'a UserId>,
) -> Option<Result<Vec<DrivePerson>, Fault>> {
    let mut missing: Vec<UserId> = Vec::new();
    for id in shown {
        if !held.iter().any(|person| person.user_id == *id) && !missing.contains(id) {
            missing.push(id.clone());
        }
    }
    if missing.is_empty() {
        return None;
    }
    Some(
        context
            .phone()
            .document_people(&missing)
            .await
            .map(|people| people.people)
            .map_err(|error| context.fault(&error)),
    )
}

pub(super) fn record(
    people: &mut Vec<DrivePerson>,
    fault: &mut Option<Fault>,
    named: Option<Result<Vec<DrivePerson>, Fault>>,
) {
    match named {
        None => {},
        Some(Ok(found)) => {
            for person in found {
                if !people.iter().any(|held| held.user_id == person.user_id) {
                    people.push(person);
                }
            }
            *fault = None;
        },
        Some(Err(failed)) => *fault = Some(failed),
    }
}
