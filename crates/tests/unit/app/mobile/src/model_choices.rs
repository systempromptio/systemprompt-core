//! `App::model_choices` against the scripted instance: the models its
//! `/v1/models` lists, in order, labelled by display name or id, and the
//! refusal before anyone has signed in.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_mobile::{
    App, AppFacts, BrowserLauncher, MobileError, MobilePlatform, ModelChoice, Session,
    SignInOptions, SignInPath,
};
use systemprompt_scripted_instance::{ModelFixture, Route, ScriptedInstance};

const REDIRECT: &str = "http://127.0.0.1:47123/callback";

#[derive(Debug, Default)]
struct Opened(Mutex<Vec<String>>);

impl BrowserLauncher for Opened {
    fn open(&self, url: String) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(url);
    }
}

fn data_dir() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "systemprompt-mobile-model-choices-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn app() -> Arc<App> {
    App::with_data_dir(
        AppFacts {
            app_id: "io.example.app".to_owned(),
            app_version: "1.0.0".to_owned(),
            platform: MobilePlatform::Android,
            os_version: "14".to_owned(),
            product_features: Vec::new(),
            host: systemprompt_identifiers::HostId::new("fixture-host"),
            cleartext: systemprompt_mobile::CleartextPolicy {
                build: systemprompt_mobile::AppBuild::Debug,
                debug_hosts: Vec::new(),
            },
        },
        &data_dir(),
    )
    .expect("an app")
}

async fn browse(url: &str) -> String {
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("a client")
        .get(url)
        .send()
        .await
        .expect("the device-link page answers");
    response.headers()["location"]
        .to_str()
        .expect("a location")
        .to_owned()
}

async fn signed_in(instance: &ScriptedInstance, app: &App) -> Arc<Session> {
    let browser = Arc::new(Opened::default());
    let sign_in = app
        .sign_in(
            SignInOptions {
                redirect: REDIRECT.to_owned(),
                device_name: Some("phone-1".to_owned()),
                managed: None,
                person: None,
            },
            Arc::clone(&browser) as _,
        )
        .expect("a sign-in");
    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::Browser)
        .await
        .expect("chosen");
    let url = browser
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop()
        .expect("the browser sheet was opened");
    sign_in
        .browser_redirect(browse(&url).await)
        .await
        .expect("redirected");
    let session = app.session().expect("signed in");
    session.accept_key().await.expect("accepted");
    session
}

#[tokio::test]
async fn the_choices_are_the_listed_models_in_order_with_their_labels() {
    let instance = ScriptedInstance::builder()
        .models([
            ModelFixture::messages("claude-sonnet-test").named("Claude Sonnet"),
            ModelFixture::chat("gpt-test"),
        ])
        .start()
        .await
        .expect("instance");
    let app = app();
    let _session = signed_in(&instance, &app).await;

    let choices = app.model_choices().await.expect("choices");

    assert_eq!(
        choices,
        vec![
            ModelChoice {
                id: "claude-sonnet-test".to_owned(),
                label: "Claude Sonnet".to_owned(),
            },
            ModelChoice {
                id: "gpt-test".to_owned(),
                label: "gpt-test".to_owned(),
            },
        ]
    );
    assert!(
        instance
            .requests()
            .into_iter()
            .any(|record| record.route == Route::ModelList),
        "the catalog was read from /v1/models"
    );
}

#[tokio::test]
async fn a_blank_display_name_is_labelled_by_the_model_id() {
    let instance = ScriptedInstance::builder()
        .models([ModelFixture::messages("claude-haiku-test").named("  ")])
        .start()
        .await
        .expect("instance");
    let app = app();
    let _session = signed_in(&instance, &app).await;

    let choices = app.model_choices().await.expect("choices");

    assert_eq!(
        choices,
        vec![ModelChoice {
            id: "claude-haiku-test".to_owned(),
            label: "claude-haiku-test".to_owned(),
        }]
    );
}

#[tokio::test]
async fn before_sign_in_the_choices_are_refused() {
    let app = app();

    assert_eq!(app.model_choices().await, Err(MobileError::NotSignedIn));
}
