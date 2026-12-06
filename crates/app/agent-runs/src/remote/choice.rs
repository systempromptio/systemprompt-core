//! What a `Remote` start chooses for its role beside the prompt: the model
//! its prompts run on.
//!
//! A choice is vetted where it enters (a start, and a schedule's create or
//! edit): trimmed, and refused when it is blank or longer than
//! [`MAX_CHOICE_LEN`] characters. Nothing here checks the name against a
//! catalogue: the gateway resolves every prompt's model against its own and
//! refuses one it does not route, so a choice never widens what the role's
//! credential may reach.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ModelId;
use thiserror::Error;

pub const MAX_CHOICE_LEN: usize = 128;

/// Why a start's choice was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ChoiceRefused {
    #[error("a model name must not be blank")]
    BlankModel,

    #[error("a {field} name is at most {MAX_CHOICE_LEN} characters")]
    TooLong { field: &'static str },
}

pub fn vet_model(model: Option<ModelId>) -> Result<Option<ModelId>, ChoiceRefused> {
    model
        .map(|model| {
            let name = model.as_str().trim();
            if name.is_empty() {
                return Err(ChoiceRefused::BlankModel);
            }
            if name.chars().count() > MAX_CHOICE_LEN {
                return Err(ChoiceRefused::TooLong { field: "model" });
            }
            Ok(ModelId::new(name))
        })
        .transpose()
}
