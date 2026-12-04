//! The app's sign-in snapshot folded to the shared sign-in view the phone
//! shell draws: steps, the phase's fault, the lock and the instance label.

use std::time::Duration;

use systemprompt_mobile::{
    InstanceFacts, PasskeyRequest, SignInFault, SignInPath, SignInPhase, SignInSnapshot,
    SignInStep, VersionFloors,
};
use systemprompt_models::session::phase::Phase;
use systemprompt_screens::sign_in::{
    InstanceLabel, SignInFaultKind, SignInPath as ViewPath, SignInStepKind, SignInView,
};

fn snapshot(step: SignInStep, phase: SignInPhase) -> SignInSnapshot {
    SignInSnapshot {
        passkey_offered: true,
        step,
        phase,
        locked_instance: Some("https://demo.example".to_owned()),
        default_instance: Some("https://demo.example".to_owned()),
        instance: Some(InstanceFacts {
            address: "https://demo.example".to_owned(),
            display_name: Some("Demo".to_owned()),
            sign_in_hint: None,
            attachments: None,
            floors: VersionFloors {
                ios: None,
                android: None,
            },
        }),
        signed_out: None,
    }
}

#[test]
fn the_options_step_keeps_its_paths_and_the_instance_label() {
    let view = SignInView::from(&snapshot(
        SignInStep::Options {
            paths: vec![SignInPath::Browser, SignInPath::PairingCode],
        },
        SignInPhase::Content,
    ));

    assert_eq!(
        view,
        SignInView {
            step: SignInStepKind::Options {
                paths: vec![ViewPath::Browser, ViewPath::PairingCode],
            },
            phase: Phase::Content,
            locked_instance: Some("https://demo.example".to_owned()),
            instance: Some(InstanceLabel {
                address: "https://demo.example".to_owned(),
                display_name: Some("Demo".to_owned()),
            }),
        }
    );
}

#[test]
fn the_passkey_step_draws_without_its_request() {
    let view = SignInView::from(&snapshot(
        SignInStep::Passkey {
            request: PasskeyRequest {
                relying_party: "demo.example".to_owned(),
                challenge: "c2VjcmV0".to_owned(),
                allow_credentials: Vec::new(),
            },
        },
        SignInPhase::Waiting,
    ));

    assert_eq!(view.step, SignInStepKind::Passkey);
    assert_eq!(view.phase, Phase::Waiting);
}

#[test]
fn a_rate_limited_code_keeps_its_wait() {
    let view = SignInView::from(&snapshot(
        SignInStep::Pairing,
        SignInPhase::Error {
            fault: SignInFault::RateLimited {
                retry_after_secs: Some(30),
            },
        },
    ));

    assert_eq!(view.step, SignInStepKind::Pairing);
    assert_eq!(
        view.phase,
        Phase::Error(SignInFaultKind::RateLimited {
            retry_after: Some(Duration::from_secs(30)),
        })
    );
}
