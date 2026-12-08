//! The caller's own document events: a share, an access request and an
//! ownership transfer as they reach the person, read from their AG-UI stream
//! (`PhoneClient::follow_my_documents`) and told to a listener.
//!
//! Each event crosses as its `kind` (the `DocumentLiveEvent` variant in
//! snake case, such as `shared` or `access_requested`), the document it
//! names, and its whole body as JSON. The listener is told on a runtime
//! worker thread; `ended` is told once when the stream is refused. Releasing
//! the follow, or calling `cancel`, closes the stream.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use systemprompt_client::PersonDocumentStream;
use systemprompt_identifiers::DocumentId;
use systemprompt_models::documents::client::DocumentLiveEvent;
use systemprompt_traits::OwnedTask;

use super::Documents;
use crate::error::MobileError;
use crate::{features, runtime};

const KIND: &str = "kind";

/// One document event that reached the caller.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonDocumentEvent {
    pub kind: String,
    pub document_id: Option<DocumentId>,
    pub body: String,
}

/// Told each document event that reaches the caller, on a runtime worker
/// thread, and once that the stream ended.
#[uniffi::export(with_foreign)]
pub trait PersonDocumentListener: Send + Sync {
    fn event(&self, event: PersonDocumentEvent);
    fn ended(&self);
}

/// Keeps the caller's document events flowing to one listener.
#[derive(Debug, uniffi::Object)]
pub struct PersonDocumentFollow {
    task: Mutex<Option<OwnedTask<()>>>,
}

#[uniffi::export]
impl PersonDocumentFollow {
    pub fn cancel(&self) {
        self.task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

#[uniffi::export]
impl Documents {
    pub async fn follow_my_documents(
        &self,
        listener: Arc<dyn PersonDocumentListener>,
    ) -> Result<Arc<PersonDocumentFollow>, MobileError> {
        let stream = features::call(self.context.clone(), |context| async move {
            context.phone().follow_my_documents().await
        })
        .await?;
        let task = {
            let _entered = runtime::runtime()?.enter();
            OwnedTask::spawn("mobile-person-documents", relay(stream, listener))
        };
        Ok(Arc::new(PersonDocumentFollow {
            task: Mutex::new(Some(task)),
        }))
    }
}

async fn relay(mut stream: PersonDocumentStream, listener: Arc<dyn PersonDocumentListener>) {
    while let Some(event) = stream.next().await {
        if let Some(crossing) = crossing(&event) {
            listener.event(crossing);
        }
    }
    listener.ended();
}

fn crossing(event: &DocumentLiveEvent) -> Option<PersonDocumentEvent> {
    let body = serde_json::to_value(event)
        .inspect_err(|error| tracing::warn!(%error, "a document event did not encode"))
        .ok()?;
    let kind = body
        .get(KIND)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some(PersonDocumentEvent {
        kind,
        document_id: event.document_id().cloned(),
        body: body.to_string(),
    })
}
