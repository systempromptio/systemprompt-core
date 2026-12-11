//! A document's outside sharing calls sent as the person: its public links and
//! invites read, a public link made or revoked, an invite sent or revoked, a
//! grant revoked and the document handed to another owner, each at the method,
//! path and body the phone client sends it with the device's credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_device::accounts::PersonRequest;
use systemprompt_identifiers::DocumentId;
use systemprompt_models::documents::client::{InviteRequest, PublicLinkRequest, TransferRequest};

use super::person::{PersonEdit, document_path, json};
use crate::error::MobileError;

const PUBLIC_LINKS: &str = "public-links";
const INVITES: &str = "invites";
const GRANTS: &str = "grants";
const TRANSFER: &str = "transfer";
const GRANT_ID: &str = "grant_id";

pub(super) fn request(edit: &PersonEdit) -> Option<Result<PersonRequest, MobileError>> {
    let request = match edit {
        PersonEdit::ListPublicLinks { document } => {
            Ok(bare(Method::GET, document_path(document, &[PUBLIC_LINKS])))
        },
        PersonEdit::ListInvites { document } => {
            Ok(bare(Method::GET, document_path(document, &[INVITES])))
        },
        PersonEdit::CreatePublicLink {
            document,
            password,
            days,
        } => with_body(
            document_path(document, &[PUBLIC_LINKS]),
            &PublicLinkRequest {
                password: password.clone(),
                days: *days,
            },
        ),
        PersonEdit::RevokePublicLink { document, link } => Ok(bare(
            Method::DELETE,
            document_path(document, &[PUBLIC_LINKS, link.as_str()]),
        )),
        PersonEdit::Invite {
            document,
            email,
            level,
            days,
        } => with_body(
            document_path(document, &[INVITES]),
            &InviteRequest {
                email: email.clone(),
                level: *level,
                days: *days,
            },
        ),
        PersonEdit::RevokeInvite { document, invite } => Ok(bare(
            Method::DELETE,
            document_path(document, &[INVITES, invite.as_str()]),
        )),
        PersonEdit::RevokeGrant { document, grant_id } => {
            Ok(bare(Method::DELETE, grant_path(document, grant_id)))
        },
        PersonEdit::Transfer { document, to } => with_body(
            document_path(document, &[TRANSFER]),
            &TransferRequest { transfer_to: to },
        ),
        _ => return None,
    };
    Some(request)
}

fn grant_path(document: &DocumentId, grant_id: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(grant_id.as_bytes()).collect();
    format!(
        "{}?{GRANT_ID}={encoded}",
        document_path(document, &[GRANTS])
    )
}

const fn bare(method: Method, path: String) -> PersonRequest {
    PersonRequest {
        method,
        path,
        body: None,
        if_match: None,
    }
}

fn with_body(path: String, body: &impl serde::Serialize) -> Result<PersonRequest, MobileError> {
    Ok(PersonRequest {
        method: Method::POST,
        path,
        body: Some(json(body)?),
        if_match: None,
    })
}
