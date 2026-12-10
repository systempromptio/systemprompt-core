//! `/v1/models` catalog endpoint: the whole advertised model catalog.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::http::HeaderMap;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use systemprompt_extension::router::ApiHttpError;
use systemprompt_identifiers::headers::INFERENCE_PROTOCOL;
use systemprompt_manifest::bridge_profile::{CredentialFacts, is_model_servable};
use systemprompt_manifest::services::catalog::ResolvedCatalog;
use systemprompt_models::api::ApiError;
use systemprompt_models::providers::ClientFamily;

use crate::http::catalog_access::CatalogAccess;
use std::sync::Arc;
use systemprompt_gateway::surface::views::GatewaySettingsView;
use systemprompt_loader::ServicesState;

/// What `/models` reads.
///
/// The reloadable catalog and the settings view that answers whether a
/// platform credential is configured; on a host that seeds no bridge views it
/// is absent and no platform credential counts as configured.
#[derive(Clone)]
pub struct ModelsState {
    pub services: ServicesState,
    pub settings: Option<Arc<GatewaySettingsView>>,
    pub access: CatalogAccess,
}

impl std::fmt::Debug for ModelsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelsState").finish_non_exhaustive()
    }
}

#[derive(Debug, Serialize)]
pub struct RootResponse {
    pub service: &'static str,
    pub version: &'static str,
    pub endpoints: Vec<&'static str>,
}

pub async fn root() -> Json<RootResponse> {
    Json(RootResponse {
        service: "systemprompt-gateway",
        version: env!("CARGO_PKG_VERSION"),
        endpoints: vec![
            "/v1/models",
            "/v1/messages",
            "/v1/responses",
            "/v1/chat/completions",
        ],
    })
}

#[derive(Debug, Serialize)]
pub struct ModelEntry {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub id: String,
    pub display_name: String,
    pub created_at: String,
    // Why: Claude Code's gateway model discovery sizes its context window from
    // these, as it does against Anthropic's Models API; without them every
    // model is treated as 200k even when the catalog serves 1M.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_input_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct ModelsResponse {
    pub data: Vec<ModelEntry>,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_id: Option<String>,
}

/// Query parameters accepted by [`list`].
///
/// Gateway model discovery requests `/v1/models?limit=1000`. An unparseable or
/// absent value returns the whole catalog rather than failing: discovery has a
/// three-second budget and treats any non-success as "no models", so a strict
/// parse would cost the developer their picker entries over a cosmetic input.
#[derive(Debug, Default, Clone, serde::Deserialize)]
pub struct ListQuery {
    pub limit: Option<usize>,
    pub format: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OpenAiModelEntry {
    pub id: String,
    pub object: &'static str,
    pub created: u64,
    pub owned_by: &'static str,
}

#[derive(Debug, Serialize)]
pub struct OpenAiModelsResponse {
    pub object: &'static str,
    pub data: Vec<OpenAiModelEntry>,
}

pub fn list(
    state: &ModelsState,
    headers: &HeaderMap,
    axum::extract::Query(query): axum::extract::Query<ListQuery>,
) -> Result<axum::response::Response, ApiHttpError> {
    let services_state = state.services.view();
    let services = services_state.config();
    let catalog = &services_state.catalog;

    services
        .gateway_config()
        .filter(|g| g.enabled)
        .ok_or_else(|| ApiHttpError::not_found("Gateway not enabled"))?;

    // Why: the `x-inference-protocol` header is advisory, not a filter. The
    // gateway transcodes every inbound wire to every provider wire, so a client
    // that speaks one family is still served every advertised model; narrowing
    // the catalog by the header would hide models the caller can actually use.
    // The header is still parsed and validated so an unknown client family is
    // rejected rather than silently accepted.
    let _families = families_from_header(headers)?;
    let mut entries = model_entries(catalog, |name| {
        state
            .settings
            .as_ref()
            .is_some_and(|settings| settings.credential_configured(name))
    });
    let total = entries.len();
    let has_more = match query.limit {
        Some(limit) if limit < total => {
            entries.truncate(limit);
            true
        },
        _ => false,
    };

    if query.format.as_deref() == Some("openai") {
        let data = entries
            .into_iter()
            .map(|e| OpenAiModelEntry {
                id: e.id,
                object: "model",
                created: 0,
                owned_by: "systemprompt",
            })
            .collect();
        return Ok(axum::response::IntoResponse::into_response(Json(
            OpenAiModelsResponse {
                object: "list",
                data,
            },
        )));
    }

    let first_id = entries.first().map(|e| e.id.clone());
    let last_id = entries.last().map(|e| e.id.clone());

    Ok(axum::response::IntoResponse::into_response(Json(
        ModelsResponse {
            data: entries,
            has_more,
            first_id,
            last_id,
        },
    )))
}

#[derive(Debug, thiserror::Error)]
#[error("unknown {INFERENCE_PROTOCOL} value: {tag}")]
pub struct UnknownInferenceProtocol {
    pub tag: String,
}

impl From<UnknownInferenceProtocol> for ApiHttpError {
    fn from(err: UnknownInferenceProtocol) -> Self {
        Self::from(ApiError::bad_request(err.to_string()))
    }
}

pub fn families_from_header(
    headers: &HeaderMap,
) -> Result<Vec<ClientFamily>, UnknownInferenceProtocol> {
    let Some(raw) = headers
        .get(INFERENCE_PROTOCOL)
        .and_then(|v| v.to_str().ok())
    else {
        return Ok(Vec::new());
    };
    raw.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|tag| {
            ClientFamily::from_tag(tag).ok_or_else(|| UnknownInferenceProtocol {
                tag: tag.to_owned(),
            })
        })
        .collect()
}

// Why: a model whose every hop lacks a platform secret answers every request
// with an error, so listing it only puts a dead entry in the client's picker.
// This listing is not per member, so a member-paid credential counts as
// configured: whether the caller stored a key is the bridge profile's answer,
// and whether they sent their own login is the request's.
pub fn model_entries(
    catalog: &ResolvedCatalog,
    secret_present: impl Fn(&str) -> bool,
) -> Vec<ModelEntry> {
    let personal: BTreeSet<String> = catalog
        .credentials()
        .filter(|credential| credential.is_personal())
        .map(|credential| credential.id.as_str().to_owned())
        .collect();
    let facts = CredentialFacts {
        secret_present: &secret_present,
        personal_keys: &personal,
        presents_own_credential: true,
    };
    let mut by_id: BTreeMap<String, ModelEntry> = BTreeMap::new();
    for model in catalog
        .advertised_models(None)
        .filter(|model| is_model_servable(catalog, model.id.as_str(), &facts))
    {
        let id = model.id.as_str().to_owned();
        let limits = model.limits;
        by_id.insert(
            id.clone(),
            ModelEntry {
                kind: "model",
                display_name: model
                    .display_name
                    .clone()
                    .unwrap_or_else(|| humanize_model_id(&id)),
                created_at: model_created_at(&id),
                max_input_tokens: Some(limits.context_window).filter(|n| *n > 0),
                max_tokens: Some(limits.max_output_tokens).filter(|n| *n > 0),
                id,
            },
        );
    }
    by_id.into_values().collect()
}

// Why: consecutive numeric segments are a version (`4-5` is 4.5) and a
// trailing eight-digit segment is the release date, which `model_created_at`
// carries; the picker shows `Claude Haiku 4.5`, never `20251001`.
pub fn humanize_model_id(id: &str) -> String {
    let parts: Vec<&str> = id.split('-').filter(|p| !p.is_empty()).collect();
    let parts = match parts.split_last() {
        Some((last, rest)) if is_release_date(last) => rest,
        _ => parts.as_slice(),
    };
    let mut out = String::with_capacity(id.len());
    let mut prev_numeric = false;
    for part in parts {
        let numeric = part.bytes().all(|b| b.is_ascii_digit());
        if !out.is_empty() {
            out.push(if numeric && prev_numeric { '.' } else { ' ' });
        }
        if numeric {
            out.push_str(part);
        } else {
            let mut chars = part.chars();
            if let Some(c) = chars.next() {
                out.extend(c.to_uppercase());
                out.push_str(chars.as_str());
            }
        }
        prev_numeric = numeric;
    }
    out
}

fn is_release_date(part: &str) -> bool {
    part.len() == 8 && part.bytes().all(|b| b.is_ascii_digit())
}

// Why: the Unix epoch is the documented "unknown" value for this field.
pub fn model_created_at(id: &str) -> String {
    const EPOCH: &str = "1970-01-01T00:00:00Z";
    let Some(date) = id.rsplit('-').next().filter(|p| is_release_date(p)) else {
        return EPOCH.to_owned();
    };
    chrono::NaiveDate::parse_from_str(date, "%Y%m%d").map_or_else(
        |_| EPOCH.to_owned(),
        |d| format!("{}T00:00:00Z", d.format("%Y-%m-%d")),
    )
}
