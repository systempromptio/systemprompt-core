//! The bridge profile's model admission asks the authz hook about several
//! models at once, never more than its bound, keeps the catalogue order, and
//! withholds exactly the models whose probe was refused.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_catalog_fixtures::{CatalogFixture, claude_model, platform};
use systemprompt_gateway_entry::http::bridge::admission::{
    AdmissionPrincipal, ModelAdmission, PROBE_CONCURRENCY,
};
use systemprompt_governance::authz::{
    AuthzDecision, AuthzDecisionHook, AuthzRequest, DenyReason, SharedAuthzHook,
};
use systemprompt_identifiers::{ModelId, SessionId, UserId};
use systemprompt_manifest::services::catalog::{EndpointConfig, ProviderConfig, ResolvedCatalog};
use systemprompt_wire::WireProtocol;

const LATENCY: Duration = Duration::from_millis(90);

#[derive(Debug, Default)]
struct RecordingHook {
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    calls: AtomicUsize,
    refused: Option<ModelId>,
    stagger: bool,
}

fn model_of(req: &AuthzRequest) -> ModelId {
    req.context
        .gateway_invocation_model()
        .expect("gateway invocation carries its model")
}

fn refusal() -> AuthzDecision {
    AuthzDecision::Deny {
        reason: DenyReason::HookUnavailable {
            policy: "recording_hook".into(),
            detail: "probe timed out".into(),
        },
        policy: "recording_hook".into(),
    }
}

#[async_trait]
impl AuthzDecisionHook for RecordingHook {
    async fn evaluate(&self, req: AuthzRequest) -> AuthzDecision {
        self.probe(req).await
    }

    async fn probe(&self, req: AuthzRequest) -> AuthzDecision {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(now, Ordering::SeqCst);
        let latency = if self.stagger {
            LATENCY * u32::try_from(PROBE_CONCURRENCY - call % PROBE_CONCURRENCY).unwrap()
        } else {
            LATENCY
        };
        tokio::time::sleep(latency).await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        if self.refused.as_ref() == Some(&model_of(&req)) {
            refusal()
        } else {
            AuthzDecision::Allow
        }
    }
}

fn names(count: usize) -> Vec<ModelId> {
    (0..count)
        .rev()
        .map(|i| ModelId::new(format!("model-{i:02}")))
        .collect()
}

fn catalog(models: &[ModelId]) -> ResolvedCatalog {
    let mut fixture = CatalogFixture::new()
        .credential("anthropic", platform("anthropic"))
        .provider("anthropic", ProviderConfig::new("anthropic"))
        .endpoint(
            "anthropic",
            "api",
            EndpointConfig::new(WireProtocol::Anthropic, "https://a.invalid/v1"),
        );
    for id in models {
        fixture = fixture
            .model(id.as_str(), claude_model(200_000))
            .deploy(id.as_str(), ["anthropic/api"]);
    }
    fixture.build()
}

fn principal() -> AdmissionPrincipal {
    AdmissionPrincipal {
        user_id: UserId::new("admission-user"),
        roles: vec!["user".to_owned()],
        client_id: None,
        session_id: SessionId::new("admission-session"),
    }
}

async fn admit(hook: &Arc<RecordingHook>, models: &[ModelId]) -> Vec<ModelId> {
    let catalog = catalog(models);
    let shared: SharedAuthzHook = Arc::clone(hook) as SharedAuthzHook;
    let principal = principal();
    ModelAdmission {
        catalog: &catalog,
        hook: &shared,
        principal: &principal,
    }
    .retain(models.to_vec())
    .await
}

#[tokio::test(start_paused = true)]
async fn probes_overlap_within_the_bound() {
    let models = names(20);
    let hook = Arc::new(RecordingHook::default());
    let started = tokio::time::Instant::now();
    let admitted = admit(&hook, &models).await;
    let elapsed = started.elapsed();

    assert_eq!(admitted, models);
    assert_eq!(hook.calls.load(Ordering::SeqCst), models.len());
    let max = hook.max_in_flight.load(Ordering::SeqCst);
    assert!(max <= PROBE_CONCURRENCY, "{max} probes in flight");
    assert!(max > 1, "probes ran one at a time");
    let rounds = u32::try_from(models.len().div_ceil(PROBE_CONCURRENCY)).unwrap();
    assert!(
        elapsed <= LATENCY * rounds,
        "{elapsed:?} exceeds {rounds} round trips"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refused_probe_withholds_only_its_model() {
    let models = names(12);
    let refused = models[5].clone();
    let hook = Arc::new(RecordingHook {
        refused: Some(refused.clone()),
        ..RecordingHook::default()
    });
    let admitted = admit(&hook, &models).await;

    let expected: Vec<ModelId> = models.iter().filter(|m| **m != refused).cloned().collect();
    assert_eq!(admitted, expected);
}

#[tokio::test(start_paused = true)]
async fn the_catalogue_order_survives_out_of_order_completion() {
    let models = names(PROBE_CONCURRENCY * 2 + 3);
    let hook = Arc::new(RecordingHook {
        stagger: true,
        ..RecordingHook::default()
    });
    let admitted = admit(&hook, &models).await;

    assert_eq!(admitted, models);
}
