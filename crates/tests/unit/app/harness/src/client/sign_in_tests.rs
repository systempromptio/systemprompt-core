//! The two harness refusals of first run: the manifest's `error_key` read
//! as a sign-in fault, and the fault a view draws.

use systemprompt_device::client::ClientError;
use systemprompt_harness::client::sign_in::{
    SignInFault, SignInFaultKind, fault_kind, harness_refusal,
};
use systemprompt_models::bridge::session::{HARNESS_HOST_WITHHELD, HARNESS_NOT_ENABLED_FOR_USER};

fn forbidden(key: Option<&str>) -> ClientError {
    ClientError::Forbidden {
        endpoint: "GET /v1/bridge/manifest",
        error_key: key.map(str::to_owned),
    }
}

#[test]
fn each_refusal_key_names_its_fault() {
    assert_eq!(
        harness_refusal(&forbidden(Some(HARNESS_HOST_WITHHELD))),
        Some(SignInFault::HarnessHostWithheld)
    );
    assert_eq!(
        harness_refusal(&forbidden(Some(HARNESS_NOT_ENABLED_FOR_USER))),
        Some(SignInFault::HarnessNotEnabledForUser)
    );
}

#[test]
fn any_other_refusal_names_no_harness_fault() {
    assert_eq!(harness_refusal(&forbidden(None)), None);
    assert_eq!(harness_refusal(&forbidden(Some("account_inactive"))), None);
    assert_eq!(
        harness_refusal(&ClientError::Unauthorized {
            endpoint: "GET /v1/bridge/manifest",
            error_key: Some(HARNESS_HOST_WITHHELD.to_owned()),
        }),
        None,
        "only a 403 is a harness refusal"
    );
}

#[test]
fn a_view_reads_each_harness_fault_by_name() {
    assert_eq!(
        fault_kind(&SignInFault::HarnessHostWithheld),
        SignInFaultKind::HarnessHostWithheld
    );
    assert_eq!(
        fault_kind(&SignInFault::HarnessNotEnabledForUser),
        SignInFaultKind::HarnessNotEnabledForUser
    );
}
