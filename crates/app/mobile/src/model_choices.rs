//! [`ModelChoice`]: the models the signed-in instance lists to the caller
//! at `GET /v1/models`, as a model picker offers them.
//!
//! [`App::model_choices`] reads the catalog afresh on each call, in the
//! instance's order. A choice's label is the catalog's display name, or the
//! model id where the catalog gives none. The catalog marks no model as the
//! instance default, so a choice carries none.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::bridge::catalog::{CatalogModel, ModelCatalog};

use crate::app::App;
use crate::error::MobileError;
use crate::features;

/// One model the instance serves to the caller.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ModelChoice {
    pub id: String,
    pub label: String,
}

#[uniffi::export]
impl App {
    pub async fn model_choices(&self) -> Result<Vec<ModelChoice>, MobileError> {
        let context = self.signed_in()?.context()?;
        let catalog: ModelCatalog = features::call(context, |context| async move {
            context.phone().list_models().await
        })
        .await?;
        Ok(catalog.data.iter().map(choice).collect())
    }
}

fn choice(model: &CatalogModel) -> ModelChoice {
    let label = model
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(model.id.as_str())
        .to_owned();
    ModelChoice {
        id: model.id.clone(),
        label,
    }
}
