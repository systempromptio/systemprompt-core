//! A person's UI session held outside the account store, as a phone holds it:
//! opened from a device link's `ui_code` with the PKCE verifier and kept
//! through the caller's store, restored and renewed only with the device key
//! it is bound to, sent only to the person routes, ended by a refused grant
//! or an unkeepable rotation, and signed out by asking the instance to revoke
//! the family and then forgetting the kept token whatever it answered.

use std::sync::{Arc, Mutex};

use reqwest::Method;
use systemprompt_device::accounts::{
    PersonBody, PersonCallError, PersonHold, PersonHoldParts, PersonKeep, PersonKeepError,
    PersonOpenError, PersonPkce, PersonRequest, PersonStepUp,
};
use systemprompt_device::client::{CredentialError, HttpClient, PersonUiClient, SpClient};
use systemprompt_device::protocol::{Jwt, Pat, RefreshToken, UiCode};
use systemprompt_identifiers::{ClientId, DocumentRevisionId, HostId};

use crate::accounts::support::{FakeInstance, PAT, REFRESH, REFRESH_ROTATED, UI_CLIENT, UI_CODE};

#[derive(Debug, Default)]
struct MemoryKeep {
    kept: Mutex<Option<String>>,
    refuse_writes: bool,
}

impl MemoryKeep {
    fn holding(refresh: &str) -> Arc<Self> {
        Arc::new(Self {
            kept: Mutex::new(Some(refresh.to_owned())),
            refuse_writes: false,
        })
    }

    fn kept(&self) -> Option<String> {
        self.kept.lock().unwrap().clone()
    }
}

impl PersonKeep for MemoryKeep {
    fn keep(&self, refresh: &RefreshToken) -> Result<(), PersonKeepError> {
        if self.refuse_writes {
            return Err(PersonKeepError::Write);
        }
        *self.kept.lock().unwrap() = Some(refresh.expose().to_owned());
        Ok(())
    }

    fn open(&self) -> Result<Option<RefreshToken>, PersonKeepError> {
        Ok(self.kept().map(|kept| RefreshToken::new(kept).unwrap()))
    }

    fn forget(&self) -> Result<(), PersonKeepError> {
        *self.kept.lock().unwrap() = None;
        Ok(())
    }
}

fn instance(url: &str) -> SpClient {
    let http = HttpClient::new("harness-tests/0", HostId::new("harness")).unwrap();
    SpClient::new(url, http).unwrap()
}

fn parts(url: &str, device: &str, keep: Arc<MemoryKeep>) -> PersonHoldParts {
    PersonHoldParts {
        client: PersonUiClient {
            client_id: ClientId::new(UI_CLIENT),
            redirect_uri: "io.systemprompt.app:/oauth/person".to_owned(),
            scope: "user".to_owned(),
        },
        instance: instance(url),
        device: Pat::new(device).unwrap(),
        keep,
    }
}

fn documents() -> PersonRequest {
    PersonRequest {
        method: Method::GET,
        path: "/api/v1/documents".to_owned(),
        body: None,
        if_match: None,
    }
}

async fn opened(instance: &FakeInstance, keep: Arc<MemoryKeep>) -> PersonHold {
    PersonHold::open(
        parts(&instance.url, PAT, keep),
        PersonPkce::generate(),
        UiCode::new(UI_CODE).unwrap(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn the_ui_code_opens_a_held_session_whose_refresh_token_is_kept() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    let hold = opened(&instance, Arc::clone(&keep)).await;
    assert!(hold.is_held());
    assert_eq!(keep.kept().as_deref(), Some(REFRESH));
    let answer = hold.call(&documents()).await.unwrap();
    assert_eq!(answer.status, 200);
}

#[tokio::test]
async fn a_refresh_token_that_cannot_be_kept_opens_nothing() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep {
        refuse_writes: true,
        ..MemoryKeep::default()
    });
    let refused = PersonHold::open(
        parts(&instance.url, PAT, keep),
        PersonPkce::generate(),
        UiCode::new(UI_CODE).unwrap(),
    )
    .await;
    assert!(matches!(
        refused,
        Err(PersonOpenError::Keep(PersonKeepError::Write))
    ));
}

#[tokio::test]
async fn a_path_outside_the_person_routes_is_refused_before_it_is_sent() {
    let instance = FakeInstance::start().await;
    let hold = opened(&instance, Arc::new(MemoryKeep::default())).await;
    for path in [
        "/api/v1/admin/users",
        "/api/v1/core/oauth/token",
        "/api/v1/sessions",
        "/api/v1/approvals/call-1/decision",
        "/api/v1/documents/../admin/users",
        "/api/v1/documents/%2e%2e/admin",
        "/api/v1/documents/.\t./admin/users",
        "/api/v1/documentsx",
        "https://elsewhere.example/api/v1/documents",
    ] {
        let request = PersonRequest {
            path: path.to_owned(),
            ..documents()
        };
        assert!(
            matches!(
                hold.call(&request).await,
                Err(PersonCallError::NotPersonRoute)
            ),
            "{path}"
        );
    }
    assert!(hold.is_held(), "a refused path leaves the session alone");
}

#[tokio::test]
async fn a_content_commit_names_its_base_revision_as_if_match() {
    let instance = FakeInstance::start().await;
    let hold = opened(&instance, Arc::new(MemoryKeep::default())).await;
    let commit = |if_match: Option<&str>| PersonRequest {
        method: Method::PUT,
        path: "/api/v1/documents/doc-1/content".to_owned(),
        body: Some(PersonBody {
            content_type: "text/html".to_owned(),
            bytes: b"<p>edited</p>".to_vec(),
        }),
        if_match: if_match.map(|base| DocumentRevisionId::try_new(base).unwrap()),
    };
    assert_eq!(
        hold.call(&commit(Some("00000000-0000-4000-8000-000000000001")))
            .await
            .unwrap()
            .status,
        200
    );
    assert_eq!(hold.call(&commit(None)).await.unwrap().status, 409);
}

#[tokio::test]
async fn a_restored_session_renews_with_the_device_key_and_keeps_the_rotation() {
    let instance = FakeInstance::start().await;
    let keep = MemoryKeep::holding(REFRESH);
    let hold = PersonHold::restore(parts(&instance.url, PAT, Arc::clone(&keep))).unwrap();
    let answer = hold.call(&documents()).await.unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(keep.kept().as_deref(), Some(REFRESH_ROTATED));
}

#[tokio::test]
async fn a_refresh_without_the_bound_device_key_ends_the_session() {
    let instance = FakeInstance::start().await;
    let keep = MemoryKeep::holding(REFRESH);
    let hold =
        PersonHold::restore(parts(&instance.url, "sp-another-device", Arc::clone(&keep))).unwrap();
    let refused = hold.call(&documents()).await;
    assert!(matches!(
        refused,
        Err(PersonCallError::Credential(CredentialError::Refused))
    ));
    assert!(!hold.is_held());
    assert_eq!(keep.kept(), None, "a refused grant forgets the kept token");
    assert!(matches!(
        hold.call(&documents()).await,
        Err(PersonCallError::Absent)
    ));
}

#[tokio::test]
async fn nothing_kept_restores_nothing() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    assert!(PersonHold::restore(parts(&instance.url, PAT, keep)).is_none());
}

#[tokio::test]
async fn signing_out_forgets_the_token_and_reports_the_instance_confirmed() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    let hold = opened(&instance, Arc::clone(&keep)).await;
    let signed_out = hold.sign_out().await;
    assert!(signed_out.acknowledged);
    assert!(signed_out.forgotten);
    assert_eq!(keep.kept(), None);
    assert!(!hold.is_held());
    assert!(matches!(
        hold.call(&documents()).await,
        Err(PersonCallError::Absent)
    ));
}

#[tokio::test]
async fn signing_out_unreachable_still_forgets_and_says_the_instance_did_not_confirm() {
    let keep = MemoryKeep::holding(REFRESH);
    let hold = PersonHold::restore(parts("http://127.0.0.1:1", PAT, Arc::clone(&keep))).unwrap();
    let signed_out = hold.sign_out().await;
    assert!(!signed_out.acknowledged);
    assert!(signed_out.forgotten);
    assert_eq!(keep.kept(), None);
    assert!(!hold.is_held());
}

fn at(method: Method, path: &str) -> PersonRequest {
    PersonRequest {
        method,
        path: path.to_owned(),
        body: None,
        if_match: None,
    }
}

#[tokio::test]
async fn a_step_up_refusal_is_answered_typed_without_a_renewal_and_keeps_the_session() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    let hold = opened(&instance, Arc::clone(&keep)).await;
    for (method, path, max_age) in [
        (Method::PATCH, "/api/v1/documents/doc-recent", 300),
        (Method::DELETE, "/api/v1/documents/doc-recent", 300),
        (Method::POST, "/api/v1/documents/doc-recent-among", 600),
    ] {
        let answer = hold.call(&at(method, path)).await.unwrap();
        assert_eq!(answer.status, 401, "{path}");
        assert_eq!(
            answer.step_up,
            Some(PersonStepUp {
                max_age_secs: Some(max_age)
            }),
            "{path}"
        );
    }
    assert!(hold.is_held());
    assert_eq!(
        keep.kept().as_deref(),
        Some(REFRESH),
        "no renewal was spent"
    );
}

#[tokio::test]
async fn an_expired_token_is_renewed_once_and_the_call_answered() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    let hold = opened(&instance, Arc::clone(&keep)).await;
    let answer = hold
        .call(&at(Method::GET, "/api/v1/documents/doc-expired"))
        .await
        .unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(answer.step_up, None);
    assert!(hold.is_held());
    assert_eq!(keep.kept().as_deref(), Some(REFRESH_ROTATED));
}

#[tokio::test]
async fn a_renewed_token_refused_again_ends_the_session() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    let hold = opened(&instance, Arc::clone(&keep)).await;
    let answer = hold
        .call(&at(Method::GET, "/api/v1/documents/doc-revoked"))
        .await
        .unwrap();
    assert_eq!(answer.status, 401);
    assert_eq!(answer.step_up, None);
    assert!(!hold.is_held());
    assert!(matches!(
        hold.call(&documents()).await,
        Err(PersonCallError::Absent)
    ));
}

#[tokio::test]
async fn a_step_up_refusal_after_a_renewal_is_answered_typed_and_keeps_the_session() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    let hold = opened(&instance, Arc::clone(&keep)).await;
    let answer = hold
        .call(&at(
            Method::PATCH,
            "/api/v1/documents/doc-renew-then-recent",
        ))
        .await
        .unwrap();
    assert_eq!(answer.status, 401);
    assert_eq!(
        answer.step_up,
        Some(PersonStepUp {
            max_age_secs: Some(300)
        })
    );
    assert!(hold.is_held());
    assert_eq!(hold.call(&documents()).await.unwrap().status, 200);
}

#[tokio::test]
async fn a_challenge_that_is_not_one_bearer_step_up_is_read_as_a_refused_token() {
    for document in [
        "doc-two-codes",
        "doc-dpop-only",
        "doc-basic-only",
        "doc-unterminated",
        "doc-non-ascii",
        "doc-no-challenge",
    ] {
        let instance = FakeInstance::start().await;
        let keep = Arc::new(MemoryKeep::default());
        let hold = opened(&instance, Arc::clone(&keep)).await;
        let path = format!("/api/v1/documents/{document}");
        let answer = hold.call(&at(Method::GET, &path)).await.unwrap();
        assert_eq!(answer.status, 401, "{document}");
        assert_eq!(answer.step_up, None, "{document}");
        assert!(
            !hold.is_held(),
            "{document}: refused after a renewal ends it"
        );
    }
}

#[tokio::test]
async fn a_step_up_takes_its_max_age_only_from_its_own_challenge() {
    for (document, max_age) in [
        ("doc-split-lines", Some(120)),
        ("doc-step-no-age", None),
        ("doc-step-bad-age", None),
        ("doc-step-age-elsewhere", None),
        ("doc-huge", Some(30)),
    ] {
        let instance = FakeInstance::start().await;
        let keep = Arc::new(MemoryKeep::default());
        let hold = opened(&instance, Arc::clone(&keep)).await;
        let path = format!("/api/v1/documents/{document}");
        let answer = hold.call(&at(Method::PATCH, &path)).await.unwrap();
        assert_eq!(answer.status, 401, "{document}");
        assert_eq!(
            answer.step_up,
            Some(PersonStepUp {
                max_age_secs: max_age
            }),
            "{document}"
        );
        assert!(hold.is_held(), "{document}");
        assert_eq!(keep.kept().as_deref(), Some(REFRESH), "{document}");
    }
}

#[tokio::test]
async fn a_step_up_challenge_on_a_403_is_answered_untouched() {
    let instance = FakeInstance::start().await;
    let keep = Arc::new(MemoryKeep::default());
    let hold = opened(&instance, Arc::clone(&keep)).await;
    let answer = hold
        .call(&at(Method::DELETE, "/api/v1/documents/doc-step-403"))
        .await
        .unwrap();
    assert_eq!(answer.status, 403);
    assert_eq!(answer.step_up, None);
    assert!(hold.is_held());
    assert_eq!(keep.kept().as_deref(), Some(REFRESH));
}

#[test]
fn no_credential_or_hold_prints_its_secret() {
    let secret = "s3cr3t-value-0123456789";
    let printed = [
        format!("{:?}", RefreshToken::new(secret).unwrap()),
        format!("{:?}", Jwt::new(secret).unwrap()),
        format!("{:?}", UiCode::new(secret).unwrap()),
        format!("{:?}", Pat::new(secret).unwrap()),
        format!("{}", RefreshToken::new(secret).unwrap()),
        format!(
            "{:?}",
            parts("http://127.0.0.1:1", secret, MemoryKeep::holding(secret))
        ),
    ];
    for text in printed {
        assert!(!text.contains(secret), "{text}");
    }
    let pkce = PersonPkce::generate();
    let printed = format!("{pkce:?}");
    assert!(printed.contains(pkce.challenge()), "{printed}");
}
