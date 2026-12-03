//! Signed knowledge links.

use chrono::{Duration, Utc};
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, UserId};
use systemprompt_knowledge_entry::mcp::links::{
    KnowledgeLinks, LinkCheck, LinkPurpose, LinkRefusal, upload_subject,
};

fn query(url: &str, key: &str) -> String {
    url.split(['?', '&'])
        .find_map(|part| part.strip_prefix(&format!("{key}=")))
        .unwrap()
        .to_owned()
}

#[test]
fn a_download_link_verifies_until_it_expires() {
    let links = KnowledgeLinks::new(b"secret", "https://kb.example/").unwrap();
    let asset = KnowledgeAssetId::generate();
    let now = Utc::now();
    let link = links.download(&asset, now);
    assert!(
        link.url
            .starts_with("https://kb.example/api/v1/knowledge/assets/")
    );
    let expires: i64 = query(&link.url, "expires").parse().unwrap();
    let signature = query(&link.url, "sig");
    let check = LinkCheck {
        purpose: LinkPurpose::Download,
        subject: asset.as_str(),
        expires,
        signature: &signature,
    };
    assert_eq!(links.verify(&check, now), Ok(()));
    assert_eq!(
        links.verify(&check, now + Duration::hours(1)),
        Err(LinkRefusal::Expired)
    );
    let other = LinkCheck {
        purpose: LinkPurpose::Upload,
        ..check
    };
    assert_eq!(links.verify(&other, now), Err(LinkRefusal::BadSignature));
}

#[test]
fn an_upload_link_is_bound_to_its_user() {
    let links = KnowledgeLinks::new(b"secret", "https://kb.example").unwrap();
    let document = KnowledgeDocumentId::generate();
    let user = UserId::new("u-1");
    let now = Utc::now();
    let link = links.upload(&document, &user, now);
    let expires: i64 = query(&link.url, "expires").parse().unwrap();
    let signature = query(&link.url, "sig");
    let mine = upload_subject(&document, &user);
    let check = LinkCheck {
        purpose: LinkPurpose::Upload,
        subject: &mine,
        expires,
        signature: &signature,
    };
    assert_eq!(links.verify(&check, now), Ok(()));
    let theirs = upload_subject(&document, &UserId::new("u-2"));
    let stolen = LinkCheck {
        subject: &theirs,
        ..check
    };
    assert_eq!(links.verify(&stolen, now), Err(LinkRefusal::BadSignature));
}
