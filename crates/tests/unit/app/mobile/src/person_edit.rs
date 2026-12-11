//! The person's document edits: each is a request to a person route with the
//! method and path the instance serves it at, a content commit names its base
//! as `If-Match`, and every refusal of the person's session crosses as
//! `PersonAbsent`.

use reqwest::Method;
use systemprompt_device::accounts::{PersonCallError, PersonRequest};
use systemprompt_device::client::CredentialError;
use systemprompt_identifiers::{
    DocumentFolderId, DocumentId, DocumentInviteId, DocumentProposalId, DocumentRevisionId,
    PublicLinkId, UserId,
};
use systemprompt_mobile::{AccessLevel, MobileError, PersonEdit};
use systemprompt_models::bridge::person_routes::PersonRoute;

const DOCUMENT: &str = "00000000-0000-4000-8000-0000000000d1";
const REVISION: &str = "00000000-0000-4000-8000-0000000000e1";
const PROPOSAL: &str = "00000000-0000-4000-8000-0000000000f1";
const FOLDER: &str = "00000000-0000-4000-8000-0000000000a1";
const LINK: &str = "00000000-0000-4000-8000-0000000000b1";
const INVITE: &str = "00000000-0000-4000-8000-0000000000c1";

fn document() -> DocumentId {
    DocumentId::try_new(DOCUMENT).unwrap()
}

fn proposal() -> DocumentProposalId {
    DocumentProposalId::try_new(PROPOSAL).unwrap()
}

fn request(edit: &PersonEdit) -> PersonRequest {
    edit.request().unwrap()
}

fn body(request: &PersonRequest) -> serde_json::Value {
    let body = request.body.as_ref().unwrap();
    assert_eq!(body.content_type, "application/json");
    serde_json::from_slice(&body.bytes).unwrap()
}

#[test]
fn every_edit_is_a_documents_person_route_at_its_served_method_and_path() {
    let base = format!("/api/v1/documents/{DOCUMENT}");
    let edits = [
        (
            PersonEdit::CommitContent {
                document: document(),
                base: DocumentRevisionId::try_new(REVISION).unwrap(),
                content_type: "text/html".to_owned(),
                content: b"<p>edited</p>".to_vec(),
            },
            Method::PUT,
            format!("{base}/content"),
        ),
        (
            PersonEdit::AcceptProposal {
                document: document(),
                proposal: proposal(),
                note: None,
            },
            Method::POST,
            format!("{base}/proposals/{PROPOSAL}/accept"),
        ),
        (
            PersonEdit::RejectProposal {
                document: document(),
                proposal: proposal(),
                note: Some("not yet".to_owned()),
            },
            Method::POST,
            format!("{base}/proposals/{PROPOSAL}/reject"),
        ),
        (
            PersonEdit::Share {
                document: document(),
                subject_kind: "user".to_owned(),
                subject_value: "user-2".to_owned(),
                level: AccessLevel::Edit,
            },
            Method::POST,
            format!("{base}/grants"),
        ),
        (
            PersonEdit::Trash {
                document: document(),
            },
            Method::DELETE,
            base.clone(),
        ),
        (
            PersonEdit::Move {
                document: document(),
                folder: None,
            },
            Method::PATCH,
            base.clone(),
        ),
    ];
    for (edit, method, path) in edits {
        let request = request(&edit);
        assert_eq!(request.method, method, "{edit:?}");
        assert_eq!(request.path, path, "{edit:?}");
        assert_eq!(
            PersonRoute::admitting(&request.path),
            Some(PersonRoute::Documents),
            "{path}"
        );
    }
}

#[test]
fn a_content_commit_names_its_base_and_carries_the_bytes_as_given() {
    let request = request(&PersonEdit::CommitContent {
        document: document(),
        base: DocumentRevisionId::try_new(REVISION).unwrap(),
        content_type: "text/html".to_owned(),
        content: b"<p>edited</p>".to_vec(),
    });
    assert_eq!(
        request.if_match.as_ref().map(DocumentRevisionId::as_str),
        Some(REVISION)
    );
    let body = request.body.unwrap();
    assert_eq!(body.content_type, "text/html");
    assert_eq!(body.bytes, b"<p>edited</p>");
}

#[test]
fn only_a_content_commit_names_a_base() {
    let others = [
        PersonEdit::Trash {
            document: document(),
        },
        PersonEdit::Move {
            document: document(),
            folder: None,
        },
        PersonEdit::AcceptProposal {
            document: document(),
            proposal: proposal(),
            note: None,
        },
    ];
    for edit in others {
        assert!(request(&edit).if_match.is_none(), "{edit:?}");
    }
}

#[test]
fn the_bodies_are_what_the_instance_reads() {
    let rejected = request(&PersonEdit::RejectProposal {
        document: document(),
        proposal: proposal(),
        note: Some("not yet".to_owned()),
    });
    assert_eq!(body(&rejected), serde_json::json!({ "note": "not yet" }));
    let accepted = request(&PersonEdit::AcceptProposal {
        document: document(),
        proposal: proposal(),
        note: None,
    });
    assert_eq!(body(&accepted), serde_json::json!({}));
    let shared = request(&PersonEdit::Share {
        document: document(),
        subject_kind: "user".to_owned(),
        subject_value: "user-2".to_owned(),
        level: AccessLevel::Edit,
    });
    assert_eq!(
        body(&shared),
        serde_json::json!({
            "subject_kind": "user",
            "subject_value": "user-2",
            "level": AccessLevel::Edit.as_str(),
        })
    );
    let to_top = request(&PersonEdit::Move {
        document: document(),
        folder: None,
    });
    assert_eq!(body(&to_top), serde_json::json!({ "folder_id": null }));
    let into = request(&PersonEdit::Move {
        document: document(),
        folder: Some(DocumentFolderId::try_new(FOLDER).unwrap()),
    });
    assert_eq!(body(&into), serde_json::json!({ "folder_id": FOLDER }));
    assert!(
        request(&PersonEdit::Trash {
            document: document()
        })
        .body
        .is_none()
    );
}

#[test]
fn a_missing_or_refused_person_session_is_person_absent() {
    for error in [
        PersonCallError::Absent,
        PersonCallError::Credential(CredentialError::SignedOut),
        PersonCallError::Credential(CredentialError::Refused),
    ] {
        assert_eq!(MobileError::from(error), MobileError::PersonAbsent);
    }
    assert_eq!(
        MobileError::from(PersonCallError::Credential(CredentialError::Insecure)),
        MobileError::SecureStorageUnavailable
    );
    assert!(matches!(
        MobileError::from(PersonCallError::NotPersonRoute),
        MobileError::Internal { .. }
    ));
}

fn sharing_call(edit: &PersonEdit, method: &Method, path: &str) -> PersonRequest {
    let request = request(edit);
    assert_eq!(&request.method, method, "{edit:?}");
    assert_eq!(request.path, path, "{edit:?}");
    assert!(request.if_match.is_none(), "{edit:?}");
    assert_eq!(
        PersonRoute::admitting(&request.path),
        Some(PersonRoute::Documents),
        "{path}"
    );
    request
}

#[test]
fn listing_public_links_is_a_bodiless_get_of_the_documents_public_links() {
    let request = sharing_call(
        &PersonEdit::ListPublicLinks {
            document: document(),
        },
        &Method::GET,
        &format!("/api/v1/documents/{DOCUMENT}/public-links"),
    );
    assert!(request.body.is_none());
}

#[test]
fn listing_invites_is_a_bodiless_get_of_the_documents_invites() {
    let request = sharing_call(
        &PersonEdit::ListInvites {
            document: document(),
        },
        &Method::GET,
        &format!("/api/v1/documents/{DOCUMENT}/invites"),
    );
    assert!(request.body.is_none());
}

#[test]
fn creating_a_public_link_posts_its_password_and_days() {
    let request = sharing_call(
        &PersonEdit::CreatePublicLink {
            document: document(),
            password: Some("secret".to_owned()),
            days: Some(7),
        },
        &Method::POST,
        &format!("/api/v1/documents/{DOCUMENT}/public-links"),
    );
    assert_eq!(
        body(&request),
        serde_json::json!({ "password": "secret", "days": 7 })
    );
    let open = request(&PersonEdit::CreatePublicLink {
        document: document(),
        password: None,
        days: None,
    });
    assert_eq!(body(&open), serde_json::json!({}));
}

#[test]
fn revoking_a_public_link_deletes_it_by_id() {
    let request = sharing_call(
        &PersonEdit::RevokePublicLink {
            document: document(),
            link: PublicLinkId::new(LINK),
        },
        &Method::DELETE,
        &format!("/api/v1/documents/{DOCUMENT}/public-links/{LINK}"),
    );
    assert!(request.body.is_none());
}

#[test]
fn an_invite_posts_its_email_level_and_days() {
    let request = sharing_call(
        &PersonEdit::Invite {
            document: document(),
            email: "guest@example.com".to_owned(),
            level: AccessLevel::Comment,
            days: None,
        },
        &Method::POST,
        &format!("/api/v1/documents/{DOCUMENT}/invites"),
    );
    assert_eq!(
        body(&request),
        serde_json::json!({ "email": "guest@example.com", "level": AccessLevel::Comment })
    );
}

#[test]
fn revoking_an_invite_deletes_it_by_id() {
    let request = sharing_call(
        &PersonEdit::RevokeInvite {
            document: document(),
            invite: DocumentInviteId::new(INVITE),
        },
        &Method::DELETE,
        &format!("/api/v1/documents/{DOCUMENT}/invites/{INVITE}"),
    );
    assert!(request.body.is_none());
}

#[test]
fn revoking_a_grant_deletes_the_grants_with_the_grant_id_encoded_in_the_query() {
    let request = sharing_call(
        &PersonEdit::RevokeGrant {
            document: document(),
            grant_id: "user:a b&c".to_owned(),
        },
        &Method::DELETE,
        &format!("/api/v1/documents/{DOCUMENT}/grants?grant_id=user%3Aa+b%26c"),
    );
    assert!(request.body.is_none());
}

#[test]
fn a_transfer_posts_the_new_owner() {
    let request = sharing_call(
        &PersonEdit::Transfer {
            document: document(),
            to: UserId::new("user-2"),
        },
        &Method::POST,
        &format!("/api/v1/documents/{DOCUMENT}/transfer"),
    );
    assert_eq!(
        body(&request),
        serde_json::json!({ "transfer_to": "user-2" })
    );
}
