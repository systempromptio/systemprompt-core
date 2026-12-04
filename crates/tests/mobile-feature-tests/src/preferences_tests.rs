//! Preferences: settings kept through the app's store, and a store that
//! cannot write leaves the settings as they were.

use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_harness::client::preferences::{Settings, ThemeChoice};
use systemprompt_identifiers::PhoneFeatureId;
use systemprompt_mobile::{SettingsStore, SettingsStoreError};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::signed_in;

struct Store {
    kept: Mutex<Option<Settings>>,
    writable: bool,
}

impl SettingsStore for Store {
    fn load(&self) -> Option<Settings> {
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, settings: Settings) -> Result<(), SettingsStoreError> {
        if !self.writable {
            return Err(SettingsStoreError::Unwritable);
        }
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(settings);
        Ok(())
    }
}

#[tokio::test]
async fn a_theme_is_kept_through_the_apps_store() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let store = Arc::new(Store {
        kept: Mutex::new(None),
        writable: true,
    });
    let preferences = phone.app.preferences(Arc::clone(&store) as _).unwrap();

    preferences.set_theme(ThemeChoice::Dark).await.unwrap();

    let state = preferences.state();
    assert_eq!(state.settings.theme, ThemeChoice::Dark);
    assert!(!state.save_failed);
    assert_eq!(store.load().map(|kept| kept.theme), Some(ThemeChoice::Dark));
    assert!(
        state
            .support
            .admitted
            .contains(&PhoneFeatureId::new("preferences"))
    );
    assert_eq!(
        state.support.instance,
        phone.session.state().instance.address
    );
}

#[tokio::test]
async fn a_store_that_cannot_write_keeps_the_settings_as_they_were() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let preferences = phone
        .app
        .preferences(Arc::new(Store {
            kept: Mutex::new(None),
            writable: false,
        }))
        .unwrap();

    preferences.set_notifications(false).await.unwrap();

    let state = preferences.state();
    assert!(state.settings.notifications);
    assert!(state.save_failed);
}
