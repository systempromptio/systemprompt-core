//! The two host refusals of first run: the manifest's `error_key` read
//! as a sign-in fault, and the fault a view draws.

use systemprompt_device::client::ClientError;
use systemprompt_harness::client::sign_in::{
    SignInFault, SignInFaultKind, fault_kind, host_refusal,
};
use systemprompt_models::bridge::session::{HOST_NOT_ENABLED_FOR_USER, HOST_WITHHELD};

fn forbidden(key: Option<&str>) -> ClientError {
    ClientError::Forbidden {
        endpoint: "GET /v1/bridge/manifest",
        error_key: key.map(str::to_owned),
    }
}

#[test]
fn each_refusal_key_names_its_fault() {
    assert_eq!(
        host_refusal(&forbidden(Some(HOST_WITHHELD))),
        Some(SignInFault::HostWithheld)
    );
    assert_eq!(
        host_refusal(&forbidden(Some(HOST_NOT_ENABLED_FOR_USER))),
        Some(SignInFault::HostNotEnabledForUser)
    );
}

#[test]
fn any_other_refusal_names_no_harness_fault() {
    assert_eq!(host_refusal(&forbidden(None)), None);
    assert_eq!(host_refusal(&forbidden(Some("account_inactive"))), None);
    assert_eq!(
        host_refusal(&ClientError::Unauthorized {
            endpoint: "GET /v1/bridge/manifest",
            error_key: Some(HOST_WITHHELD.to_owned()),
        }),
        None,
        "only a 403 is a host refusal"
    );
}

#[test]
fn a_view_reads_each_harness_fault_by_name() {
    assert_eq!(
        fault_kind(&SignInFault::HostWithheld),
        SignInFaultKind::HarnessHostWithheld
    );
    assert_eq!(
        fault_kind(&SignInFault::HostNotEnabledForUser),
        SignInFaultKind::HarnessNotEnabledForUser
    );
}
