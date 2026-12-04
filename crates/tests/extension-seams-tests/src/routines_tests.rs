use axum::Router;
use axum::routing::get;
use serde_json::json;
use systemprompt::device::client::SpClient;
use systemprompt::routines::RoutinesConfig;
use systemprompt::routines::farm::{FarmConfig, FarmRetryPolicy};
use systemprompt::routines::store::{ChangesPage, GovernedSync, SyncCall, SyncExchange};
use systemprompt_identifiers::McpServerId;
use systemprompt_scripted_instance::ScriptedInstance;

use crate::support::{credentials, http};

fn config() -> RoutinesConfig {
    RoutinesConfig {
        routines_path: "/api/fixture/routines/v1".to_owned(),
        chats_path: "/api/fixture/chats/v1".to_owned(),
        plans_dir: ".fixture/plans".into(),
        routine_context: "fixture_routine".to_owned(),
        plan_context: "fixture_plan".to_owned(),
        farm: FarmConfig {
            server: McpServerId::new("fixture-farm"),
            policy: FarmRetryPolicy::default(),
        },
    }
}

fn product_routes(config: &RoutinesConfig) -> Router {
    let page = json!({ "routines": [], "cursor": "c-1", "more": false });
    Router::new().route(
        &format!("{}/changes", config.routines_path),
        get(move || {
            let page = page.clone();
            async move { axum::Json(page) }
        }),
    )
}

async fn sync_against(
    config: &RoutinesConfig,
    served: &RoutinesConfig,
) -> (Option<u16>, Vec<String>) {
    let instance = ScriptedInstance::builder()
        .with_routes(product_routes(served))
        .start()
        .await
        .expect("instance");
    let client = SpClient::new(instance.base_url(), http()).expect("client");
    let sync = GovernedSync::new(&client, &config.routines_path, http(), credentials());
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
    let config = config();
    let (status, paths) = sync_against(&config, &config).await;
    assert_eq!(status, Some(200));
    assert_eq!(paths, ["/api/fixture/routines/v1/changes"]);
}

#[tokio::test]
async fn a_root_the_instance_does_not_mount_is_refused_by_the_fallback() {
    let served = config();
    let mut asked = config();
    asked.routines_path = "/api/elsewhere/routines/v1".to_owned();
    let (status, paths) = sync_against(&asked, &served).await;
    assert_eq!(status, Some(404));
    assert_eq!(paths, ["/api/elsewhere/routines/v1/changes"]);
}
