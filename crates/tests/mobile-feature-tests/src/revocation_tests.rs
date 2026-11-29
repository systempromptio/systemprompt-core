//! Sign-out ends every feature object built from the session: its actions
//! end in a refused credential, its streams stop, its constructors refuse,
//! and the next user's objects start from nothing.

use systemprompt_mobile::{FeatureFault, FeaturePhase, MobileError, StreamPhase};
use systemprompt_models::sessions::SessionState;
use systemprompt_scripted_instance::{ScriptedInstance, SessionScript};

use crate::fixture::{sign_in_on, signed_in, summary, until};

fn refused(phase: &FeaturePhase) -> bool {
    *phase
        == FeaturePhase::Error {
            fault: FeatureFault::CredentialRefused,
        }
}

fn ended(stream: &StreamPhase) -> bool {
    *stream
        == StreamPhase::Failed {
            fault: FeatureFault::CredentialRefused,
        }
}

#[tokio::test]
async fn objects_of_a_signed_out_session_stop_and_refuse() {
    let held = summary(SessionState::Running, 1);
    let context_id = held.context_id.clone();
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(held).hold_open())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = phone.app.inbox().unwrap();
    let runs = phone.app.runs().unwrap();
    let run = runs.open(context_id.clone()).await.unwrap();
    let chat = phone.app.chat().unwrap();
    let conversation = chat.open(context_id.clone()).await.unwrap();
    let documents = phone.app.documents().unwrap();
    inbox.refresh().await.unwrap();

    phone.session.sign_out().await.unwrap();

    until(|| run.state(), |state| ended(&state.stream)).await;
    until(|| conversation.state(), |state| ended(&state.stream)).await;
    inbox.refresh().await.unwrap();
    assert!(refused(&inbox.state().phase), "{:?}", inbox.state().phase);
    run.refresh().await.unwrap();
    assert!(refused(&run.state().phase));
    assert_eq!(documents.list().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(runs.list().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(phone.app.inbox().map(|_| ()), Err(MobileError::NotSignedIn));

    sign_in_on(&phone.app, &instance).await;
    inbox.refresh().await.unwrap();
    assert!(
        refused(&inbox.state().phase),
        "the old object stays refused"
    );
    let fresh = phone.app.inbox().unwrap();
    assert_eq!(fresh.state().phase, FeaturePhase::Loading);
    assert!(fresh.state().notifications.is_empty());
}
