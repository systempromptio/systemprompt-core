//! [`DocumentList`]: the caller's documents and folders, matched by name,
//! inside a folder, page by page, with their owners named. A scope lists
//! another set (shared with the caller, recent, or those a conversation
//! touched) from its top level; with none it is the instance's own listing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_client::DocumentListing;
use systemprompt_identifiers::DocumentFolderId;
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::documents::client::{DriveDocument, DriveFolder, DrivePerson, DriveScope};

use super::{name, record};
use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

const PAGE: u32 = 25;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentListState {
    pub phase: Phase,
    pub scope: Option<DriveScope>,
    pub query: Option<String>,
    pub folder: Option<DocumentFolderId>,
    pub folders: Vec<DriveFolder>,
    pub documents: Vec<DriveDocument>,
    pub next_cursor: Option<String>,
    pub people: Vec<DrivePerson>,
    pub people_fault: Option<Fault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentListAction {
    Refresh,
    Scope(Option<DriveScope>),
    Search(Option<String>),
    OpenFolder(Option<DocumentFolderId>),
    NextPage,
}

#[derive(Debug, Clone)]
pub struct DocumentList {
    cell: StateCell<DocumentListState>,
    context: ClientContext,
}

impl DocumentList {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Documents)?;
        Ok(Self {
            cell: StateCell::new(DocumentListState {
                phase: Phase::Loading,
                scope: None,
                query: None,
                folder: None,
                folders: Vec::new(),
                documents: Vec::new(),
                next_cursor: None,
                people: Vec::new(),
                people_fault: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> DocumentListState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<DocumentListState> {
        &self.cell
    }

    pub async fn act(&self, action: DocumentListAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            DocumentListAction::Refresh => self.load(None).await,
            DocumentListAction::Scope(scope) => {
                self.restart(|state| {
                    state.scope = scope;
                    state.folder = None;
                });
                self.load(None).await;
            },
            DocumentListAction::Search(query) => {
                self.restart(|state| state.query = query.filter(|text| !text.trim().is_empty()));
                self.load(None).await;
            },
            DocumentListAction::OpenFolder(folder) => {
                self.restart(|state| state.folder = folder);
                self.load(None).await;
            },
            DocumentListAction::NextPage => {
                if let Some(cursor) = self.state().next_cursor {
                    self.load(Some(cursor)).await;
                }
            },
        }
    }

    fn restart(&self, change: impl FnOnce(&mut DocumentListState)) {
        self.cell.update(|state| {
            change(state);
            state.folders.clear();
            state.documents.clear();
            state.next_cursor = None;
            state.refreshed_at = None;
            state.phase = Phase::Loading;
        });
    }

    async fn load(&self, cursor: Option<String>) {
        let appending = cursor.is_some();
        let DocumentListState {
            scope,
            query,
            folder,
            ..
        } = self.state();
        let listing = DocumentListing {
            scope: scope.as_ref(),
            query: query.as_deref(),
            folder: folder.as_ref(),
            cursor: cursor.as_deref(),
            limit: Some(PAGE),
        };
        match self.context.phone().list_documents(&listing).await {
            Ok(listing) => {
                let now = self.context.now();
                let mut current = true;
                self.cell.update(|state| {
                    if state.scope != scope || state.query != query || state.folder != folder {
                        current = false;
                        return;
                    }
                    if appending {
                        state.folders.extend(listing.folders);
                        state.documents.extend(listing.documents);
                    } else {
                        state.folders = listing.folders;
                        state.documents = listing.documents;
                    }
                    state.phase =
                        Phase::loaded(!state.documents.is_empty() || !state.folders.is_empty());
                    state.next_cursor = listing.next_cursor;
                    state.refreshed_at = Some(now);
                });
                if current {
                    self.name_people().await;
                }
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }

    async fn name_people(&self) {
        let state = self.state();
        let owners = state
            .folders
            .iter()
            .map(|folder| &folder.owner_user_id)
            .chain(
                state
                    .documents
                    .iter()
                    .map(|document| &document.owner_user_id),
            );
        let named = name(&self.context, &state.people, owners).await;
        self.cell
            .update(|state| record(&mut state.people, &mut state.people_fault, named));
    }
}
