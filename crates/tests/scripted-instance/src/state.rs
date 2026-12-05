//! What a started instance holds and its router reads: the fixtures, the
//! keys, the request log, the script cursor and the in-memory stores.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::http::{HeaderMap, Method};
use chrono::{DateTime, Utc};
use serde_json::Value;
use systemprompt_models::bridge::clients::DiscoveryClients;
use systemprompt_models::bridge::governance_decisions::GovernanceDecisionView;
use systemprompt_models::sessions::InstanceModePolicy;

use crate::mobile::AndroidPackage;
use crate::routes::release::HarnessRelease;
use tokio::sync::watch;

use crate::access::{AppearanceScript, PairingRefusal, RefusedPairingCode};
use crate::guard;
use crate::harness::HarnessScript;
use crate::manifest::ManifestFixture;
use crate::mobile::MobileStore;
use crate::model::ModelFixture;
use crate::record::{RecordedBody, RequestRecord, Route};
use crate::routes::brain::BrainStore;
use crate::routes::consumer::ConsumerStore;
use crate::routes::drive::DriveStore;
use crate::script::{Aside, ModelScript, Respond, Turn};
use crate::token::Keys;
use crate::user::{TestPat, TestUser};
use crate::verdict::VerdictScript;

#[derive(Debug)]
pub(crate) struct InstanceState {
    pub(crate) user: TestUser,
    pub(crate) pat: TestPat,
    pub(crate) manifest: ManifestFixture,
    pub(crate) models: Vec<ModelFixture>,
    pub(crate) verdict: VerdictScript,
    pub(crate) script: ModelScript,
    pub(crate) title_reply: Option<String>,
    pub(crate) base_url: String,
    pub(crate) keys: Keys,
    pub(crate) hook_secret: String,
    pub(crate) requests: Mutex<Vec<RequestRecord>>,
    pub(crate) consumed_turns: AtomicUsize,
    pub(crate) arrivals: watch::Sender<u64>,
    pub(crate) codes: Mutex<Vec<String>>,
    pub(crate) redeemed: Mutex<Vec<String>>,
    pub(crate) pairing_refusals: Vec<RefusedPairingCode>,
    pub(crate) credential_mints: AtomicU32,
    pub(crate) refuse_credential_after_mints: Option<u32>,
    pub(crate) appearance: Option<AppearanceScript>,
    pub(crate) manifest_delay: Option<Duration>,
    pub(crate) manifests_served: AtomicUsize,
    pub(crate) manifest_dated: Mutex<DateTime<Utc>>,
    pub(crate) consumer: Mutex<ConsumerStore>,
    pub(crate) drive: Mutex<DriveStore>,
    pub(crate) brain: Mutex<BrainStore>,
    pub(crate) decisions: Mutex<Vec<GovernanceDecisionView>>,
    pub(crate) mobile: Mutex<MobileStore>,
    pub(crate) mode_policy: InstanceModePolicy,
    pub(crate) clients: DiscoveryClients,
    pub(crate) harness: HarnessScript,
    pub(crate) android_package: Option<AndroidPackage>,
    pub(crate) harness_release: Option<HarnessRelease>,
    pub(crate) open_streams: AtomicUsize,
    pub(crate) refusing: AtomicBool,
    pub(crate) key_rotated: AtomicBool,
    pub(crate) person: Mutex<PersonGrant>,
}

/// The person's UI session as the instance holds it: the PKCE challenge the
/// device-link page carried, and the live access and refresh tokens.
#[derive(Debug, Default)]
pub(crate) struct PersonGrant {
    pub(crate) challenge: Option<String>,
    pub(crate) access: Option<String>,
    pub(crate) refresh: Option<String>,
    pub(crate) issued: u32,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug)]
pub(crate) struct Arrival {
    pub(crate) method: Method,
    pub(crate) path: String,
    pub(crate) query: Option<String>,
    pub(crate) headers: HeaderMap,
    pub(crate) body: RecordedBody,
}

/// What the code exchange makes of one code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Redemption {
    Redeemed,
    Spent,
    Unknown,
    Refused(PairingRefusal),
}

#[derive(Debug, Clone)]
pub(crate) enum Decision {
    Turn(Box<Turn>),
    Refused(String),
}

#[derive(Debug, Clone)]
pub(crate) struct Admitted {
    pub(crate) sequence: u64,
    pub(crate) body: RecordedBody,
    pub(crate) decision: Option<Decision>,
}

impl Admitted {
    pub(crate) fn json(&self) -> &Value {
        self.body.json().unwrap_or(&Value::Null)
    }
}

impl InstanceState {
    pub(crate) fn admit(&self, arrival: Arrival, wants_turn: bool) -> Admitted {
        let route = Route::of(&arrival.path);
        let mut requests = lock(&self.requests);
        let sequence = u64::try_from(requests.len()).unwrap_or(u64::MAX);
        let (decision, purpose) = if wants_turn {
            let (decision, purpose) = self.decide(arrival.body.json().unwrap_or(&Value::Null));
            (Some(decision), purpose)
        } else {
            (None, None)
        };
        let admitted = Admitted {
            sequence,
            body: arrival.body.clone(),
            decision,
        };
        let unscripted_reason = match &admitted.decision {
            Some(Decision::Refused(reason)) => Some(reason.clone()),
            Some(Decision::Turn(_)) | None => None,
        };
        requests.push(RequestRecord {
            sequence,
            route,
            method: arrival.method,
            path: arrival.path,
            query: arrival.query,
            headers: arrival.headers,
            body: arrival.body,
            unscripted: unscripted_reason.is_some(),
            unscripted_reason,
            purpose,
        });
        drop(requests);
        self.arrivals.send_modify(|count| *count += 1);
        admitted
    }

    fn decide(&self, request: &Value) -> (Decision, Option<String>) {
        match self.script.aside_for(&guard::system_text(request)) {
            Some(aside) => {
                let answer = Turn {
                    respond: aside.respond.clone(),
                    ..Turn::default()
                };
                (
                    Decision::Turn(Box::new(answer)),
                    Some(aside.purpose.clone()),
                )
            },
            None => match self.title_reply.as_ref() {
                Some(reply) if guard::is_title_call(request) => {
                    let answer = Turn {
                        respond: vec![Respond::Text(reply.clone())],
                        ..Turn::default()
                    };
                    (
                        Decision::Turn(Box::new(answer)),
                        Some(Aside::TITLE.to_owned()),
                    )
                },
                _ => (self.next_turn(request), None),
            },
        }
    }

    fn next_turn(&self, request: &Value) -> Decision {
        let index = self.consumed_turns.load(Ordering::SeqCst);
        let Some(turn) = self.script.turns.get(index) else {
            return Decision::Refused(format!(
                "the script has no turn left for this request ({index} consumed)"
            ));
        };
        match guard::check(&turn.expect, request) {
            Ok(()) => {
                self.consumed_turns.store(index + 1, Ordering::SeqCst);
                Decision::Turn(Box::new(turn.clone()))
            },
            Err(mismatch) => {
                tracing::error!(turn = index, %mismatch, "model request does not match its turn");
                Decision::Refused(format!("turn {index}: {mismatch}"))
            },
        }
    }

    /// Marks the request at `sequence` as unscripted, after its handler
    /// found that it named something no fixture holds.
    pub(crate) fn flag_unscripted(&self, sequence: u64, reason: String) {
        let mut requests = lock(&self.requests);
        if let Some(record) = requests
            .iter_mut()
            .find(|record| record.sequence == sequence)
        {
            record.unscripted = true;
            record.unscripted_reason = Some(reason);
        }
        drop(requests);
        self.arrivals.send_modify(|count| *count += 1);
    }

    pub(crate) fn issue_code(&self) -> String {
        let code = format!("code-{:032x}", rand::random::<u128>());
        lock(&self.codes).push(code.clone());
        code
    }

    pub(crate) fn redeem_code(&self, code: &str) -> Redemption {
        if let Some(refused) = self.pairing_refusals.iter().find(|held| held.code == code) {
            return Redemption::Refused(refused.refusal.clone());
        }
        let mut codes = lock(&self.codes);
        let found = codes
            .iter()
            .position(|issued| issued == code)
            .map(|at| codes.swap_remove(at));
        drop(codes);
        let mut redeemed = lock(&self.redeemed);
        if let Some(code) = found {
            redeemed.push(code);
            return Redemption::Redeemed;
        }
        if redeemed.iter().any(|spent| spent == code) {
            Redemption::Spent
        } else {
            Redemption::Unknown
        }
    }

    /// Counts a session mint from the personal access token, and answers
    /// whether the credential is still honoured; once it is not, every
    /// session-token request is refused too.
    pub(crate) fn mint_honoured(&self) -> bool {
        let mints = self
            .credential_mints
            .fetch_add(1, Ordering::SeqCst)
            .saturating_add(1);
        let honoured = self
            .refuse_credential_after_mints
            .is_none_or(|after| mints <= after);
        if !honoured {
            self.refusing.store(true, Ordering::SeqCst);
        }
        honoured
    }
}
