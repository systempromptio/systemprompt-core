//! Home assembled from the admitted machines, and sign-out through
//! preferences (scenario 22 from the settings screen).

use std::sync::Arc;

use parking::MemoryPreferences;
use systemprompt_harness::client::core::Phase;
use systemprompt_harness::client::home::{Home, HomeAction};
use systemprompt_harness::client::preferences::{Preferences, PreferencesAction, ThemeChoice};
use systemprompt_harness::client::session::SignOutReason;
use systemprompt_models::sessions::{ExecutionMode, SessionState};
use systemprompt_scripted_instance::{ApprovalScript, ScriptedInstance, SessionScript};

use crate::fixture::{approval, signed_in, summary};

mod parking {
    use std::sync::Mutex;

    use systemprompt_harness::client::preferences::{
        PreferenceStore, PreferenceStoreError, Settings,
    };

    #[derive(Debug, Default)]
    pub(crate) struct MemoryPreferences(pub(crate) Mutex<Option<Settings>>);

    impl PreferenceStore for MemoryPreferences {
        fn load(&self) -> Option<Settings> {
            *self.0.lock().unwrap()
        }

        fn save(&self, settings: &Settings) -> Result<(), PreferenceStoreError> {
            *self.0.lock().unwrap() = Some(*settings);
            Ok(())
        }
    }
}

#[tokio::test]
async fn home_shows_active_runs_and_pending_approvals_from_their_machines() {
    let running = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let finished = summary(ExecutionMode::Remote, SessionState::Completed, 2);
    let pending = approval(30);
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(running.clone()))
        .session(SessionScript::new(finished))
        .approval(ApprovalScript::pending(pending.clone()))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let home = Home::new(&phone.context);
    let loading = home.state().phase;

    home.act(HomeAction::Refresh).await;
    let state = home.state();

    assert_eq!(loading, Phase::Loading);
    assert_eq!(state.phase, Phase::Content);
    assert_eq!(state.active_runs, Some(vec![running]));
    assert_eq!(state.pending_approvals, Some(vec![pending]));
    assert_eq!(state.unread, Some(0));
}

#[tokio::test]
async fn home_with_nothing_active_is_empty() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let home = Home::new(&phone.context);

    home.act(HomeAction::Refresh).await;

    assert_eq!(home.state().phase, Phase::Empty);
}

#[tokio::test]
async fn preferences_keep_the_theme_and_sign_out_the_session() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let store = Arc::new(MemoryPreferences::default());
    let preferences = Preferences::new(
        &phone.context,
        phone.session.clone(),
        Arc::clone(&store) as _,
    )
    .unwrap();

    preferences
        .act(PreferencesAction::SetTheme(ThemeChoice::Dark))
        .await;
    preferences.act(PreferencesAction::SignOut).await;

    assert_eq!(preferences.state().settings.theme, ThemeChoice::Dark);
    assert_eq!(
        store.0.lock().unwrap().map(|settings| settings.theme),
        Some(ThemeChoice::Dark)
    );
    assert_eq!(
        preferences.state().diagnostics.instance,
        instance.base_url()
    );
    assert_eq!(
        phone
            .session
            .state()
            .signed_out
            .map(|signed_out| signed_out.reason),
        Some(SignOutReason::UserSignedOut)
    );
}
