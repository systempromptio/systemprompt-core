//! A page republishing itself: who may, and what a publish must be.
//!
//! The page must declare `artifact` (without `publish: false`;
//! `not_declared` otherwise) and be an HTML document, the viewer must be
//! able to edit it (`not_writer`), and the HTML must be a whole page,
//! starting with its doctype (`invalid_content`), of at most
//! [`MAX_PAGE_BYTES`] (`too_large`). The write is compare-and-set on the
//! version the viewer loaded: a base that is not the head is a `conflict`
//! naming the live version.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentRevisionId;
use systemprompt_models::documents::live_pages::{Capabilities, LivePageCode, PublishRequest};
use systemprompt_models::documents::{AccessLevel, DocumentFormat};

use super::LivePageRefusal;

pub const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const DOCTYPE: &str = "<!doctype html";

pub fn admit_publish(
    manifest: Option<&Capabilities>,
    format: DocumentFormat,
    access: AccessLevel,
    head: Option<&DocumentRevisionId>,
    request: &PublishRequest,
) -> Result<DocumentRevisionId, LivePageRefusal> {
    if !manifest.is_some_and(Capabilities::publishes) || format != DocumentFormat::Html {
        return Err(LivePageRefusal::new(
            LivePageCode::NotDeclared,
            "this page does not declare `artifact`",
        ));
    }
    if access < AccessLevel::Edit {
        return Err(LivePageRefusal::new(
            LivePageCode::NotWriter,
            "the viewer cannot edit this page",
        ));
    }
    if request.html.len() > MAX_PAGE_BYTES {
        return Err(LivePageRefusal::new(
            LivePageCode::TooLarge,
            "the page is larger than a publish may be",
        ));
    }
    if !is_whole_page(&request.html) {
        return Err(LivePageRefusal::new(
            LivePageCode::InvalidContent,
            "a publish is a whole page that starts with its doctype",
        ));
    }
    let Some(head) = head else {
        return Err(LivePageRefusal::new(
            LivePageCode::NotDeclared,
            "this page has no version to replace",
        ));
    };
    if &request.base_revision != head {
        return Err(LivePageRefusal::conflict(head.clone()));
    }
    Ok(head.clone())
}

#[must_use]
pub fn is_whole_page(html: &str) -> bool {
    html.trim_start_matches('\u{feff}')
        .trim_start()
        .get(..DOCTYPE.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(DOCTYPE))
}
