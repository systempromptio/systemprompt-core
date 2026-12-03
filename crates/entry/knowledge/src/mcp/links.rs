//! Signed links: a download of one file, or an upload into one document, without a token.
//!
//! A link names its subject and an expiry and carries an HMAC-SHA256 over
//! both under the instance's link key, so whoever holds it may use it until it
//! expires and may not change what it points at. [`KnowledgeLinks::verify`] is
//! what the signed routes check, in constant time.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Duration, Utc};
use hmac::{Hmac, KeyInit, Mac};
use schemars::JsonSchema;
use serde::Serialize;
use sha2::Sha256;
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, UserId};

use crate::paths::KNOWLEDGE_BASE;

pub const SIGNED_ASSET: &str = "/assets/{asset_id}/signed";
pub const SIGNED_UPLOAD: &str = "/documents/{document_id}/assets/signed";
pub const LINK_TTL_MINUTES: i64 = 15;

type LinkMac = Hmac<Sha256>;

/// What a signed link lets its holder do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkPurpose {
    Download,
    Upload,
}

impl LinkPurpose {
    const fn tag(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Upload => "upload",
        }
    }
}

/// A link and when it stops working.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct KnowledgeSignedLink {
    pub url: String,
    pub expires_at: DateTime<Utc>,
}

/// Why a signed link was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LinkRefusal {
    #[error("the link has expired")]
    Expired,
    #[error("the link signature does not match")]
    BadSignature,
}

/// The link key was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the knowledge link key is not a usable HMAC key")]
pub struct LinkKeyError;

/// One link to check: what it is for, its subject, expiry and signature.
#[derive(Debug, Clone, Copy)]
pub struct LinkCheck<'a> {
    pub purpose: LinkPurpose,
    pub subject: &'a str,
    pub expires: i64,
    pub signature: &'a str,
}

/// Signs and checks the links of one instance.
#[derive(Clone)]
pub struct KnowledgeLinks {
    key: LinkMac,
    base_url: String,
}

impl std::fmt::Debug for KnowledgeLinks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KnowledgeLinks")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl KnowledgeLinks {
    pub fn new(key: &[u8], base_url: &str) -> Result<Self, LinkKeyError> {
        let key = <LinkMac as KeyInit>::new_from_slice(key).map_err(|_length| LinkKeyError)?;
        Ok(Self {
            key,
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    pub fn download(&self, asset: &KnowledgeAssetId, now: DateTime<Utc>) -> KnowledgeSignedLink {
        let path = SIGNED_ASSET.replace("{asset_id}", asset.as_str());
        self.link(LinkPurpose::Download, asset.as_str(), &path, now)
    }

    pub fn upload(
        &self,
        document: &KnowledgeDocumentId,
        user: &UserId,
        now: DateTime<Utc>,
    ) -> KnowledgeSignedLink {
        let path = SIGNED_UPLOAD.replace("{document_id}", document.as_str());
        let subject = upload_subject(document, user);
        let mut link = self.link(LinkPurpose::Upload, &subject, &path, now);
        link.url.push_str(&format!("&user={}", user.as_str()));
        link
    }

    pub fn verify(&self, check: &LinkCheck<'_>, now: DateTime<Utc>) -> Result<(), LinkRefusal> {
        if now.timestamp() > check.expires {
            return Err(LinkRefusal::Expired);
        }
        let given = hex::decode(check.signature).map_err(|_decode| LinkRefusal::BadSignature)?;
        self.mac(check.purpose, check.subject, check.expires)
            .verify_slice(&given)
            .map_err(|_mismatch| LinkRefusal::BadSignature)
    }

    fn link(
        &self,
        purpose: LinkPurpose,
        subject: &str,
        path: &str,
        now: DateTime<Utc>,
    ) -> KnowledgeSignedLink {
        let expires_at = now + Duration::minutes(LINK_TTL_MINUTES);
        let expires = expires_at.timestamp();
        let signature = hex::encode(self.mac(purpose, subject, expires).finalize().into_bytes());
        KnowledgeSignedLink {
            url: format!(
                "{}{KNOWLEDGE_BASE}{path}?expires={expires}&sig={signature}",
                self.base_url
            ),
            expires_at,
        }
    }

    fn mac(&self, purpose: LinkPurpose, subject: &str, expires: i64) -> LinkMac {
        let mut mac = self.key.clone();
        mac.update(format!("{}:{subject}:{expires}", purpose.tag()).as_bytes());
        mac
    }
}

pub fn upload_subject(document: &KnowledgeDocumentId, user: &UserId) -> String {
    format!("{}:{}", document.as_str(), user.as_str())
}
