//! The `ai` member's composed provides: the sealed repositories, keyed from
//! the sealed secret store, the caller-bound personal credential view built
//! from them and conferred on `gateway-http`, and the sealed inference
//! provider and the AI service it is, read by members that embed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::prelude::*;
use systemprompt_manifest::Config;
use systemprompt_manifest::services::ServicesView;
use systemprompt_models::ai::DynAiProvider;
use systemprompt_security::at_rest::{AtRestCipher, MasterKey};
use systemprompt_security::credential::TokenCache;
use systemprompt_traits::{
    DynAiSessionProvider, DynContextMaterializer, ProviderTokenCache, SecretLookup, SecretStore,
    ToolProvider,
};

use crate::error::AiError;
use crate::repository::{AiRepositories, AiRequestRepositories};
use crate::services::core::{InferenceNotConfigured, InferenceUnavailable};
use crate::services::tools::NoopToolProvider;
use crate::{AiService, AiServiceProviders, PersonalProviderCredentials};

pub(crate) fn repositories(r: &Resolved<'_>) -> Result<Arc<AiRepositories>, ProvideError> {
    let db = r.get::<DbPool>()?;
    let cipher = match MasterKey::from_store(&*r.get::<Arc<dyn SecretStore>>()?) {
        Ok(key) => AtRestCipher::for_member(
            &key,
            &systemprompt_identifiers::ExtensionId::new(crate::repository::CREDENTIALS_OWNER),
        )
        .unwrap_or_else(|_unkeyable| AtRestCipher::withheld()),
        Err(error) => {
            tracing::warn!(
                error = %error,
                "the encryption master key is not held here; personal provider keys refuse every seal and open"
            );
            AtRestCipher::withheld()
        },
    };
    Ok(Arc::new(AiRepositories::new(&db, cipher)))
}

pub(crate) fn personal_credentials(
    r: &Resolved<'_>,
) -> Result<Arc<PersonalProviderCredentials>, ProvideError> {
    let repositories = r.get::<Arc<AiRepositories>>()?;
    let tokens: Arc<dyn ProviderTokenCache> = r.get::<Arc<TokenCache>>()?;
    Ok(Arc::new(PersonalProviderCredentials::new(
        repositories.user_provider_credentials.clone(),
        tokens,
    )))
}

pub(crate) fn personal_credential_names(
    r: &Resolved<'_>,
) -> Result<systemprompt_extension::router::DynPersonalCredentialNames, ProvideError> {
    Ok(personal_credentials(r)?)
}

// Why: an instance with no inference configured holds no AI service;
// withholding it lets every reader take it as absent, and the inference provide
// below logs why.
pub(crate) fn service(r: &Resolved<'_>) -> Result<Arc<AiService>, ProvideError> {
    if r.optional::<DynAiSessionProvider>().is_none() {
        return Err(ProvideError::Withheld);
    }
    build_service(r)?.map_err(|_unconfigured| ProvideError::Withheld)
}

pub(crate) fn inference(r: &Resolved<'_>) -> Result<DynAiProvider, ProvideError> {
    if let Some(service) = r.optional::<Arc<AiService>>() {
        return Ok(service);
    }
    if r.optional::<DynAiSessionProvider>().is_none() {
        return Ok(Arc::new(InferenceNotConfigured::new(
            InferenceUnavailable::NoSessionProvider,
        )));
    }
    match build_service(r)? {
        Ok(service) => Ok(service),
        Err(error) => {
            tracing::warn!(error = %error, "Inference is not configured; the AI provider refuses every call");
            Ok(Arc::new(InferenceNotConfigured::new(
                InferenceUnavailable::NotConfigured(Arc::new(error)),
            )))
        },
    }
}

fn build_service(r: &Resolved<'_>) -> Result<Result<Arc<AiService>, AiError>, ProvideError> {
    let db = r.get::<DbPool>()?;
    let services = r.get::<ServicesView>()?;
    let tools = r
        .optional::<Arc<dyn ToolProvider>>()
        .unwrap_or_else(|| Arc::new(NoopToolProvider::new()));
    let Some(sessions) = r.optional::<DynAiSessionProvider>() else {
        return Err(ProvideError::Withheld);
    };
    let providers = AiServiceProviders {
        tools,
        sessions,
        provider_tokens: r.get::<Arc<TokenCache>>()?,
        secrets: r.get::<Arc<dyn SecretLookup>>()?,
        session_ttl_seconds: r.get::<Arc<Config>>()?.jwt_access_token_expiration,
    };
    let config = services.config();
    Ok(AiService::new(
        Arc::clone(&services.catalog),
        &config.ai,
        providers,
        &AiRequestRepositories::new(&db),
    )
    .map(|service| {
        let service = match r.optional::<DynContextMaterializer>() {
            Some(materializer) => service.with_context_materializer(materializer),
            None => service,
        };
        Arc::new(service)
    }))
}
