//! The caller purposes an administrator may bind to a service account's key.
//!
//! A purpose is an opaque string to core: it is forwarded to the credential
//! broker, which decides what it admits. The families an operator lets an
//! administrator bind are therefore the profile's
//! (`security.api_keys.issuable_purposes`), not core's. Each entry is a
//! [`PurposePattern`]: `:`-separated segments, each a literal or `*`, where
//! `*` stands for one non-empty segment. `farm:*` admits `farm:tenant-a` and
//! `workflow:*:write` admits `workflow:def-1:write`.
//!
//! The purposes core itself mints are capabilities (a document upload or
//! download link), so a pattern may not name one of [`CORE_PURPOSE_FAMILIES`]:
//! its first segment is a literal and is not one of them. An empty
//! [`IssuablePurposes`] admits nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const DOCUMENT_UPLOAD_PURPOSE: &str = "document_upload";
pub const DOCUMENT_UPLOAD_DOWNLOAD_PURPOSE: &str = "document_upload_download";
pub const DOCUMENT_DOWNLOAD_PURPOSE: &str = "document_download";

pub const CORE_PURPOSE_FAMILIES: [&str; 3] = [
    DOCUMENT_UPLOAD_PURPOSE,
    DOCUMENT_UPLOAD_DOWNLOAD_PURPOSE,
    DOCUMENT_DOWNLOAD_PURPOSE,
];

pub const MAX_PURPOSE_BYTES: usize = 256;

const SEPARATOR: char = ':';
const WILDCARD: &str = "*";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PurposePatternError {
    #[error("a purpose pattern must not be empty")]
    Empty,

    #[error("a purpose pattern must be at most {MAX_PURPOSE_BYTES} bytes")]
    TooLong,

    #[error("a purpose pattern must not contain control characters or whitespace")]
    InvalidCharacter,

    #[error("a purpose pattern must not contain an empty segment")]
    EmptySegment,

    #[error("a purpose pattern must start with a literal family, not `*`")]
    LeadingWildcard,

    #[error("`*` must be a whole segment of a purpose pattern")]
    PartialWildcard,

    #[error("the `{0}` purpose family is issued by core and cannot be listed")]
    CoreFamily(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Literal(String),
    Any,
}

/// One entry of the issuable-purpose allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurposePattern {
    segments: Vec<Segment>,
}

impl PurposePattern {
    pub fn parse(pattern: &str) -> Result<Self, PurposePatternError> {
        if pattern.is_empty() {
            return Err(PurposePatternError::Empty);
        }
        if pattern.len() > MAX_PURPOSE_BYTES {
            return Err(PurposePatternError::TooLong);
        }
        if pattern.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err(PurposePatternError::InvalidCharacter);
        }
        let segments = pattern
            .split(SEPARATOR)
            .map(|segment| match segment {
                "" => Err(PurposePatternError::EmptySegment),
                WILDCARD => Ok(Segment::Any),
                literal if literal.contains(WILDCARD) => Err(PurposePatternError::PartialWildcard),
                literal => Ok(Segment::Literal(literal.to_owned())),
            })
            .collect::<Result<Vec<_>, _>>()?;
        match segments.first() {
            Some(Segment::Literal(family)) if CORE_PURPOSE_FAMILIES.contains(&family.as_str()) => {
                Err(PurposePatternError::CoreFamily(family.clone()))
            },
            Some(Segment::Literal(_)) => Ok(Self { segments }),
            Some(Segment::Any) | None => Err(PurposePatternError::LeadingWildcard),
        }
    }

    #[must_use]
    pub fn matches(&self, purpose: &str) -> bool {
        let mut parts = purpose.split(SEPARATOR);
        self.segments.iter().all(|segment| {
            parts.next().is_some_and(|part| match segment {
                Segment::Literal(literal) => part == literal,
                Segment::Any => !part.is_empty(),
            })
        }) && parts.next().is_none()
    }
}

/// The purposes an administrator may bind to a service account's key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IssuablePurposes {
    patterns: Vec<PurposePattern>,
}

impl IssuablePurposes {
    pub fn from_patterns<S: AsRef<str>>(patterns: &[S]) -> Result<Self, PurposePatternError> {
        patterns
            .iter()
            .map(|pattern| PurposePattern::parse(pattern.as_ref()))
            .collect::<Result<Vec<_>, _>>()
            .map(|patterns| Self { patterns })
    }

    #[must_use]
    pub fn admits(&self, purpose: &str) -> bool {
        purpose.len() <= MAX_PURPOSE_BYTES
            && !purpose.chars().any(|c| c.is_control() || c.is_whitespace())
            && self.patterns.iter().any(|pattern| pattern.matches(purpose))
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.patterns.is_empty()
    }
}
