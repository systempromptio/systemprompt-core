//! The routes a device sends a person's UI session to.
//!
//! A device holding a person's UI session sends that token to these routes
//! only. The instance admits the `ui` audience on exactly the routes it
//! reserves for `ContextKind::UserUi`, and a test holds this list to that
//! reservation. [`PersonRoute::admitting`] reads a request path: one outside
//! the list, or one that could resolve outside it (a dot segment, an encoded
//! dot or slash, an encoded `%` a second decoding would turn into one, a
//! backslash, a `;` path parameter, a control or whitespace character a URL
//! parser drops), is no person route, so the caller refuses it before anything
//! is sent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::modules::ApiPaths;

/// A route that takes a person's UI session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PersonRoute {
    Revoke,
    Documents,
    Uploads,
    DocumentFolders,
}

impl PersonRoute {
    pub const ALL: [Self; 4] = [
        Self::Revoke,
        Self::Documents,
        Self::Uploads,
        Self::DocumentFolders,
    ];

    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::Revoke => ApiPaths::OAUTH_REVOKE,
            Self::Documents => ApiPaths::DOCUMENTS,
            Self::Uploads => ApiPaths::UPLOADS,
            Self::DocumentFolders => ApiPaths::DOCUMENT_FOLDERS,
        }
    }

    #[must_use]
    pub const fn covers_subpaths(self) -> bool {
        !matches!(self, Self::Revoke)
    }

    #[must_use]
    pub fn admitting(path: &str) -> Option<Self> {
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let lowered = path.to_ascii_lowercase();
        let ambiguous = path.chars().any(|c| c.is_control() || c.is_whitespace())
            || lowered.contains("%2e")
            || lowered.contains("%2f")
            || lowered.contains("%5c")
            || lowered.contains("%25")
            || path.contains(['\\', ';'])
            || path
                .split('/')
                .any(|segment| segment == "." || segment == "..");
        if ambiguous {
            return None;
        }
        Self::ALL.into_iter().find(|route| route.admits(path))
    }

    fn admits(self, path: &str) -> bool {
        let base = self.path();
        path == base
            || (self.covers_subpaths()
                && path
                    .strip_prefix(base)
                    .is_some_and(|rest| rest.starts_with('/')))
    }
}
