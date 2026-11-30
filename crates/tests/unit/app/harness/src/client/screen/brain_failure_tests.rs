use systemprompt_device::client::{ClientError, CredentialError};
use systemprompt_harness::client::screen::brain::{BrainFailure, failure_of_client};

#[test]
fn client_errors_reduce_to_what_the_person_can_act_on() {
    assert_eq!(
        failure_of_client(&ClientError::Credential(CredentialError::SignedOut)),
        BrainFailure::SignedOut
    );
}
