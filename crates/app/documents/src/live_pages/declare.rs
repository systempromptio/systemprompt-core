//! Declaring what a live page calls: the manifest writer.
//!
//! An author declares the capabilities of an HTML page they can edit
//! (`not_writer` otherwise; a page of another format is a `bad_request`).
//! A declaration is checked the way a call will be
//! ([`super::LivePages::check_declaration_as`]: the shape, each server here,
//! on and open to pages, each tool allowed by the policy and listed for the
//! author), and a refused one writes nothing. An accepted one replaces the
//! page's manifest whole under [`CONTRACT_VERSION`]; `{}` clears it, so the
//! page is no longer live. This is the dynapps `documents` server's
//! `capabilities` argument, as one call the tool and the route share.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentId;
use systemprompt_models::documents::live_pages::{CONTRACT_VERSION, Capabilities, LivePageCode};
use systemprompt_models::documents::{AccessLevel, DocumentFormat};

use super::{
    LivePageActor, LivePageRefusal, LivePageStore, LivePageTools, LivePages, StoredManifest,
};

/// What a declaration did to the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declared {
    Recorded,
    Cleared,
}

/// The page a declaration is about, as its author sees it.
#[derive(Debug, Clone, Copy)]
pub struct DeclaredPage<'a> {
    pub document: &'a DocumentId,
    pub format: DocumentFormat,
    pub access: AccessLevel,
}

/// Everything one declaration is checked and written against.
#[derive(Clone, Copy)]
pub struct Declaration<'a> {
    pub live: &'a LivePages,
    pub store: &'a dyn LivePageStore,
    pub tools: &'a dyn LivePageTools,
    pub author: LivePageActor<'a>,
}

impl std::fmt::Debug for Declaration<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Declaration")
            .field("author", &self.author.user.id)
            .finish_non_exhaustive()
    }
}

pub async fn declare(
    declaration: Declaration<'_>,
    page: DeclaredPage<'_>,
    capabilities: &Capabilities,
) -> Result<Declared, LivePageRefusal> {
    if page.format != DocumentFormat::Html {
        return Err(LivePageRefusal::new(
            LivePageCode::BadRequest,
            "only an HTML page declares capabilities",
        ));
    }
    if page.access < AccessLevel::Edit {
        return Err(LivePageRefusal::new(
            LivePageCode::NotWriter,
            "only a person who can edit the page declares its capabilities",
        ));
    }
    if capabilities.is_empty() {
        declaration
            .store
            .delete_manifest(page.document)
            .await
            .map_err(|error| LivePageRefusal::internal(&error))?;
        return Ok(Declared::Cleared);
    }
    declaration
        .live
        .check_declaration_as(capabilities, declaration.author, declaration.tools)
        .await?;
    let manifest = StoredManifest {
        capabilities: capabilities.clone(),
        contract_version: CONTRACT_VERSION.to_owned(),
    };
    declaration
        .store
        .set_manifest(page.document, &manifest, &declaration.author.user.id)
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    Ok(Declared::Recorded)
}
