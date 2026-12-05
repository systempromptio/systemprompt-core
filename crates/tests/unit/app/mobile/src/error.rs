//! Every client failure crosses the boundary as a typed `MobileError`.

use std::io;

use systemprompt_client::{ClientError, LimitRefusal, PhoneError, ProtocolFailure, Refusal};
use systemprompt_device::secure::SecureError;
use systemprompt_mobile::{Limit, MobileError};

#[test]
fn a_missing_route_is_not_found() {
    let error = MobileError::from(ClientError::from_response(404, "missing".to_owned()));
    assert_eq!(error, MobileError::NotFound);
}

#[test]
fn any_other_status_is_a_refusal_that_carries_it() {
    for status in [400, 401, 403, 429, 500, 503] {
        let error = MobileError::from(ClientError::from_response(status, String::new()));
        assert_eq!(error, MobileError::Refused { status });
    }
}

#[test]
fn a_timeout_is_a_network_failure() {
    assert_eq!(
        MobileError::from(ClientError::Timeout),
        MobileError::Network
    );
}

#[test]
fn an_internal_failure_carries_a_correlation_id_and_no_cause() {
    let cause = serde_json::from_str::<serde_json::Value>("{not json").expect_err("invalid json");
    let error = MobileError::from(ClientError::JsonError(cause));
    let MobileError::Internal { correlation_id } = &error else {
        panic!("expected an internal error, got {error:?}");
    };
    assert_eq!(correlation_id.len(), 36);
    assert_eq!(
        error.to_string(),
        format!("internal error {correlation_id}")
    );
}

#[test]
fn two_internal_failures_have_distinct_correlation_ids() {
    let first = MobileError::from(ClientError::StreamEndedWithoutExitCode);
    let second = MobileError::from(ClientError::StreamEndedWithoutExitCode);
    assert_ne!(first, second);
}

#[test]
fn a_policy_refusal_of_an_allow_is_its_own_error() {
    let refused = PhoneError::from_status(403, Some("approval_policy_denied".to_owned()), None);
    assert!(matches!(refused, PhoneError::PolicyDenied));
    assert_eq!(MobileError::from(refused), MobileError::PolicyDenied);
    assert!(matches!(
        PhoneError::from_status(403, Some("forbidden".to_owned()), None),
        PhoneError::Forbidden(_)
    ));
}

#[test]
fn every_phone_client_failure_maps_to_what_the_app_acts_on() {
    let refusal = || Refusal {
        status: 403,
        error_key: Some("forbidden".to_owned()),
        at_limit: None,
    };
    assert_eq!(
        MobileError::from(PhoneError::Unauthorised),
        MobileError::NotSignedIn
    );
    assert_eq!(
        MobileError::from(PhoneError::Forbidden(refusal())),
        MobileError::Forbidden
    );
    assert_eq!(
        MobileError::from(PhoneError::NotFound(refusal())),
        MobileError::NotFound
    );
    assert_eq!(
        MobileError::from(PhoneError::BelowMinimumVersion),
        MobileError::VersionTooOld
    );
    assert_eq!(
        MobileError::from(PhoneError::from_status(502, None, None)),
        MobileError::Refused { status: 502 }
    );
    assert_eq!(
        MobileError::from(PhoneError::LimitRefused(LimitRefusal::AttachmentsDisabled)),
        MobileError::LimitRefused {
            limit: Limit::AttachmentsDisabled
        }
    );
    assert_eq!(
        MobileError::from(PhoneError::from_status(
            429,
            Some("rate_limited".to_owned()),
            None
        )),
        MobileError::LimitRefused {
            limit: Limit::Instance {
                status: 429,
                error_key: Some("rate_limited".to_owned()),
            }
        }
    );
    assert!(matches!(
        MobileError::from(PhoneError::Protocol(ProtocolFailure::UnusableBaseUrl)),
        MobileError::Internal { .. }
    ));
}

#[test]
fn a_gated_key_asks_for_the_user_and_a_rejected_seal_asks_for_sign_in() {
    assert_eq!(
        MobileError::from(SecureError::UserPresenceRequired),
        MobileError::UserPresenceRequired
    );
    assert_eq!(
        MobileError::from(SecureError::Rejected {
            source: io::Error::other("bad tag")
        }),
        MobileError::CredentialRejected
    );
    assert_eq!(
        MobileError::from(SecureError::Unsupported),
        MobileError::SecureStorageUnavailable
    );
}

#[test]
fn a_refused_certificate_is_not_a_network_failure() {
    use systemprompt_client::{CertificateRefusal, PhoneError, TransportFailure};

    for refusal in [
        CertificateRefusal::Untrusted,
        CertificateRefusal::HostnameMismatch,
        CertificateRefusal::Expired,
        CertificateRefusal::Other,
    ] {
        let error = MobileError::from(PhoneError::Transport {
            kind: TransportFailure::Certificate { refusal },
            source: None,
        });
        assert_eq!(error, MobileError::CertificateRefused { refusal });
    }
}
