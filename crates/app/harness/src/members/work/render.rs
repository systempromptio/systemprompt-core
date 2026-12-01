//! The text of the "Working on" section, one shape per kind of subject.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::run::extension::PromptSection;
use systemprompt_models::work::WorkContext;

pub const HEADING: &str = "Working on";

#[must_use]
pub fn work_section(work: &WorkContext) -> PromptSection {
    PromptSection {
        heading: HEADING.to_owned(),
        text: work_text(work),
    }
}

#[must_use]
pub fn work_text(work: &WorkContext) -> String {
    match work {
        WorkContext::Document {
            id,
            title,
            revision,
        } => {
            let mut text = format!(
                "The person has the document {title:?} (id {id}) open in the working pane beside this chat"
            );
            match revision {
                Some(revision) => text.push_str(&format!(", at revision {revision}.")),
                None => text.push('.'),
            }
            text.push_str(
                " When they say \"this document\" they mean this one. Read it with drive_read. Change it only \
                 through drive_propose_edit: its document_id and base_revision default to this document. Each \
                 change shows in the working pane as a proposal the person reviews there and accepts or \
                 rejects; never say a change has landed before they accept it.",
            );
            text
        },
        WorkContext::Artifact { id, title } => format!(
            "The person has the artifact {title:?} (id {id}) open in the working pane beside this chat. Change it \
             only through artifact_update, passing the version you last read as the current version; the pane \
             shows each new version."
        ),
        WorkContext::Fact { id, title } => format!(
            "The person has the team-memory fact {title:?} (id {id}) open in the working pane beside this chat. \
             Read it with brain_lookup; challenge it with brain_dispute. A person confirms, retracts and edits facts."
        ),
        WorkContext::Decision { id, title } => format!(
            "The person has the decision {title:?} (id {id}) open in the working pane beside this chat. Treat it \
             as the subject of the conversation; a person records and changes decisions."
        ),
        WorkContext::Notice { id, title } => format!(
            "The person has the notice {title:?} (id {id}) open in the working pane beside this chat. Treat it as \
             the subject of the conversation."
        ),
    }
}
