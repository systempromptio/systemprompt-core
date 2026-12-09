use std::sync::atomic::{AtomicUsize, Ordering};

use systemprompt_device::client::{
    AuthRefusal, ClientError, CredentialError, CredentialSource, Freshness, with_jwt,
};
use systemprompt_device::protocol::Jwt;

struct Source {
    mints: AtomicUsize,
    rejections: AtomicUsize,
}

#[async_trait::async_trait]
impl CredentialSource for Source {
    async fn jwt(&self, freshness: Freshness) -> Result<Jwt, CredentialError> {
        if freshness == Freshness::Fresh {
            self.mints.fetch_add(1, Ordering::SeqCst);
            return Ok(Jwt::new("fresh.token.value").unwrap());
        }
        Ok(Jwt::new("held.token.value").unwrap())
    }

    async fn rejected(&self) {
        self.rejections.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn with_jwt_re_mints_once() {
    let source = Source {
        mints: AtomicUsize::new(0),
        rejections: AtomicUsize::new(0),
    };
    let value = with_jwt(&source, |jwt| async move {
        if jwt.expose() == "held.token.value" {
            Err(ClientError::Unauthorized {
                endpoint: "GET /v1/bridge/whoami",
                error_key: None,
            })
        } else {
            Ok(jwt.expose().to_owned())
        }
    })
    .await
    .unwrap();
    assert_eq!(value, "fresh.token.value");
    assert_eq!(source.mints.load(Ordering::SeqCst), 1);
    assert_eq!(source.rejections.load(Ordering::SeqCst), 0);

    let calls = AtomicUsize::new(0);
    let refused: Result<(), ClientError> = with_jwt(&source, |_jwt| {
        calls.fetch_add(1, Ordering::SeqCst);
        async {
            Err(ClientError::Unauthorized {
                endpoint: "GET /v1/bridge/whoami",
                error_key: None,
            })
        }
    })
    .await;
    let refused = refused.unwrap_err();
    assert!(matches!(
        &refused,
        ClientError::RouteRefused {
            endpoint: "GET /v1/bridge/whoami",
            ..
        }
    ));
    assert!(refused.is_route_refused());
    assert!(!refused.is_unauthorized());
    assert_eq!(refused.status(), Some(401));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(source.rejections.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_route_refusing_twice_is_typed_and_leaves_the_account_signed_in() {
    let source = Source {
        mints: AtomicUsize::new(0),
        rejections: AtomicUsize::new(0),
    };
    let result: Result<(), ClientError> = with_jwt(&source, |_jwt| async {
        Err(ClientError::Unauthorized {
            endpoint: "GET /v1/bridge/notifications",
            error_key: Some("member_route".to_owned()),
        })
    })
    .await;
    match result {
        Err(ClientError::RouteRefused {
            endpoint,
            error_key,
        }) => {
            assert_eq!(endpoint, "GET /v1/bridge/notifications");
            assert_eq!(error_key.as_deref(), Some("member_route"));
        },
        other => panic!("expected a route refusal, got {other:?}"),
    }
    assert_eq!(source.mints.load(Ordering::SeqCst), 1);
    assert_eq!(source.rejections.load(Ordering::SeqCst), 0);
    let still = with_jwt(&source, |jwt| async move { Ok::<_, ClientError>(jwt) })
        .await
        .unwrap();
    assert_eq!(still.expose(), "held.token.value");
}

#[tokio::test]
async fn a_refused_mint_fails_the_call_as_the_credential() {
    struct MintRefused;

    #[async_trait::async_trait]
    impl CredentialSource for MintRefused {
        async fn jwt(&self, freshness: Freshness) -> Result<Jwt, CredentialError> {
            if freshness == Freshness::Fresh {
                return Err(CredentialError::Refused);
            }
            Ok(Jwt::new("held.token.value").unwrap())
        }

        async fn rejected(&self) {}
    }

    let calls = AtomicUsize::new(0);
    let result: Result<(), ClientError> = with_jwt(&MintRefused, |_jwt| {
        calls.fetch_add(1, Ordering::SeqCst);
        async {
            Err(ClientError::Unauthorized {
                endpoint: "GET /v1/bridge/whoami",
                error_key: None,
            })
        }
    })
    .await;
    assert!(matches!(
        result,
        Err(ClientError::Credential(CredentialError::Refused))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_source_that_cannot_hand_out_a_token_fails_the_call() {
    struct SignedOut;

    #[async_trait::async_trait]
    impl CredentialSource for SignedOut {
        async fn jwt(&self, _freshness: Freshness) -> Result<Jwt, CredentialError> {
            Err(CredentialError::SignedOut)
        }

        async fn rejected(&self) {}
    }

    let calls = AtomicUsize::new(0);
    let result: Result<(), ClientError> = with_jwt(&SignedOut, |_jwt| {
        calls.fetch_add(1, Ordering::SeqCst);
        async { Ok(()) }
    })
    .await;
    assert!(matches!(
        result,
        Err(ClientError::Credential(CredentialError::SignedOut))
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn auth_refusal_tells_signed_out_from_a_refusing_route_from_forbidden() {
    let route = ClientError::RouteRefused {
        endpoint: "GET /v1/bridge/notifications",
        error_key: None,
    };
    assert_eq!(route.auth_refusal(), Some(AuthRefusal::RouteRefused));
    let once = ClientError::Unauthorized {
        endpoint: "GET /v1/bridge/notifications",
        error_key: None,
    };
    assert_eq!(once.auth_refusal(), Some(AuthRefusal::RouteRefused));
    let forbidden = ClientError::Forbidden {
        endpoint: "GET /v1/bridge/notifications",
        error_key: Some("not_member".to_owned()),
    };
    assert_eq!(forbidden.auth_refusal(), Some(AuthRefusal::Forbidden));
    for credential in [CredentialError::SignedOut, CredentialError::Refused] {
        assert_eq!(
            ClientError::Credential(credential).auth_refusal(),
            Some(AuthRefusal::SignedOut)
        );
    }
    let minted = ClientError::Credential(CredentialError::Mint(Box::new(ClientError::Forbidden {
        endpoint: "POST /v1/auth/bridge/pat",
        error_key: None,
    })));
    assert_eq!(minted.auth_refusal(), Some(AuthRefusal::Forbidden));
    let busy = ClientError::RateLimited {
        endpoint: "GET /v1/bridge/notifications",
        retry_after: None,
    };
    assert_eq!(busy.auth_refusal(), None);
}
