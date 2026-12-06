use axum::Router;
use axum::routing::get;
use serde_json::json;
use systemprompt::device::client::SpClient;
use systemprompt::routines::store::{ChangesPage, GovernedSync, SyncCall, SyncExchange};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::support::{credentials, http};

const ROUTINES_PATH: &str = "/api/fixture/routines/v1";

fn product_routes(routines_path: &str) -> Router {
    let page = json!({ "routines": [], "cursor": "c-1", "more": false });
    Router::new().route(
        &format!("{routines_path}/changes"),
        get(move || {
            let page = page.clone();
            async move { axum::Json(page) }
        }),
    )
}

async fn sync_against(routines_path: &str, served: &str) -> (Option<u16>, Vec<String>) {
    let instance = ScriptedInstance::builder()
        .with_routes(product_routes(served))
        .start()
        .await
        .expect("instance");
    let client = SpClient::new(instance.base_url(), http()).expect("client");
    let sync = GovernedSync::new(&client, routines_path, http(), credentials());
    let answer = sync.exchange(SyncCall::changes(None)).await;
    if let Some(answer) = answer.as_ref().filter(|answer| answer.status == 200) {
        let page: ChangesPage = serde_json::from_slice(&answer.body).expect("page");
        assert_eq!(page.cursor, "c-1");
    }
    let paths = instance
        .requests()
        .into_iter()
        .map(|record| record.path)
        .collect();
    instance.shutdown().await.expect("shutdown");
    (answer.map(|answer| answer.status), paths)
}

#[tokio::test]
async fn routines_sync_reaches_routes_mounted_under_the_configured_root() {
    let (status, paths) = sync_against(ROUTINES_PATH, ROUTINES_PATH).await;
    assert_eq!(status, Some(200));
    assert_eq!(paths, ["/api/fixture/routines/v1/changes"]);
}

#[tokio::test]
async fn a_root_the_instance_does_not_mount_is_refused_by_the_fallback() {
    let (status, paths) = sync_against("/api/elsewhere/routines/v1", ROUTINES_PATH).await;
    assert_eq!(status, Some(404));
    assert_eq!(paths, ["/api/elsewhere/routines/v1/changes"]);
}
