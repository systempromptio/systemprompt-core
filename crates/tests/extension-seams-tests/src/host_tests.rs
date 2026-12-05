use serde_json::json;
use systemprompt::device::client::{ClientError, ManifestFetch, SpClient};
use systemprompt::device::protocol::Pat;
use systemprompt_identifiers::{HostProductId, PluginId, headers};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::hook_events::HookEvent;
use systemprompt_models::bridge::host::{
    ConfigOwner, HookFamily, HostAppKind, HostCatalog, HostDescriptor,
};
use systemprompt_models::bridge::session::{HOST_NOT_ENABLED_FOR_USER, HOST_WITHHELD};
use systemprompt_models::origin::{
    ClassificationInput, ClassificationRejection, ClientAttestation, ClientKind, StainlessHeaders,
    classify,
};
use systemprompt_scripted_instance::{Event, HarnessScript, RequestRecord, ScriptedInstance};

use crate::support::{FIXTURE_HOST, host, http};

fn fixture_host() -> HostDescriptor {
    HostDescriptor {
        id: host(),
        product: HostProductId::try_new("fixture").expect("product id"),
        app_kind: HostAppKind::DesktopApp,
        config_owner: ConfigOwner::Host,
        min_bridge_version: None,
        hook_family: HookFamily::HostOwned,
        skill_layout: systemprompt_models::bridge::host::SkillLayout::Claude,
    }
}

fn declaring_catalog() -> HostCatalog {
    HostCatalog::bridge_hosts()
        .with(fixture_host())
        .expect("fixture host added")
}

fn declared<'a>(hosts: &'a HostCatalog, client: &'a str) -> ClassificationInput<'a> {
    ClassificationInput {
        principal_is_bridge: false,
        hosts,
        declared_client: Some(client),
        declared_attestation: None,
        user_agent: None,
        stainless: StainlessHeaders::default(),
        body: b"{}",
    }
}

fn by_agent<'a>(hosts: &'a HostCatalog, agent: &'a str) -> ClassificationInput<'a> {
    ClassificationInput {
        declared_client: None,
        user_agent: Some(agent),
        ..declared(hosts, agent)
    }
}

fn header<'a>(record: &'a RequestRecord, name: &str) -> Option<&'a str> {
    record
        .headers
        .get(name)
        .and_then(|value| value.to_str().ok())
}

#[test]
fn the_gateway_attributes_a_declared_host_only_when_the_catalog_names_it() {
    let catalog = declaring_catalog();
    let classified = classify(&declared(&catalog, FIXTURE_HOST)).expect("classified");
    assert_eq!(classified.client, ClientKind::Host(host()));
    assert_eq!(classified.attestation, ClientAttestation::Declared);
    assert_eq!(
        ClientKind::parse(classified.client.as_str()).expect("stored kind reads back"),
        classified.client
    );

    let bare = HostCatalog::bridge_hosts();
    assert!(matches!(
        classify(&declared(&bare, FIXTURE_HOST)),
        Err(ClassificationRejection::MalformedDeclaredClient { .. })
    ));
}

#[test]
fn a_host_named_only_by_its_user_agent_is_attributed_only_when_declared() {
    let catalog = declaring_catalog();
    let agent = format!("{FIXTURE_HOST}/1.2.3");
    let named = classify(&by_agent(&catalog, &agent)).expect("classified");
    assert_eq!(named.client, ClientKind::Host(host()));
    let bare = HostCatalog::bridge_hosts();
    let unnamed = classify(&by_agent(&bare, &agent)).expect("classified");
    assert_ne!(unnamed.client, ClientKind::Host(host()));
}

async fn serving(script: HarnessScript) -> ScriptedInstance {
    ScriptedInstance::builder()
        .harness(script.for_host(host()))
        .start()
        .await
        .expect("instance")
}

async fn signed_in(
    instance: &ScriptedInstance,
) -> (SpClient, systemprompt::device::client::JwtSession) {
    let client = SpClient::new(instance.base_url(), http()).expect("client");
    let pat = Pat::new(instance.pat().as_str()).expect("pat");
    let session = client.mint_session(&pat, None).await.expect("signed in");
    (client, session)
}

async fn manifest(instance: &ScriptedInstance) -> Result<ManifestFetch, ClientError> {
    let (client, session) = signed_in(instance).await;
    let key = client.pubkey().await?;
    client.manifest(&session.jwt, &key, None, false).await
}

fn hook_event() -> HookEvent {
    serde_json::from_value(json!({
        "hook_event_name": "SessionStart",
        "session_id": "5b0c1a52-9a44-5d0e-8a0c-3f1d2b7c9e10",
        "native_session_id": "ses_fixture",
        "cwd": "/workspace",
        "native_host": FIXTURE_HOST,
        "event_id": "evt-1",
        "tool_name": "read",
        "tool_input": { "path": "src/lib.rs" },
        "tool_use_id": "toolu_1",
    }))
    .expect("hook event")
}

#[tokio::test]
async fn sign_in_the_manifest_and_a_hook_post_carry_the_fixture_host_end_to_end() {
    let instance = serving(HarnessScript::served(["governance"])).await;
    let (client, session) = signed_in(&instance).await;
    let key = client.pubkey().await.expect("key");
    assert!(matches!(
        client
            .manifest(&session.jwt, &key, None, false)
            .await
            .expect("the served host gets its manifest"),
        ManifestFetch::Fetched { .. }
    ));

    let plugin = PluginId::new("governance");
    let hook_client = client
        .provision_hook_client(&session.jwt)
        .await
        .expect("hook client");
    let grant = client
        .mint_hook_token(&hook_client, &plugin)
        .await
        .expect("hook token");
    client
        .track(&grant.token, &plugin, &hook_event(), None)
        .await
        .expect("tracked");
    let telemetry = instance
        .wait_for(Event::Telemetry)
        .await
        .expect("telemetry");
    assert_eq!(header(&telemetry, headers::HOST), Some(FIXTURE_HOST));

    let requests = instance.requests();
    let sign_in = requests
        .iter()
        .find(|record| record.path == ApiPaths::BRIDGE_AUTH_PAT)
        .expect("the sign-in was recorded");
    let claimed = header(sign_in, headers::CLIENT_KIND).expect("sign-in names its client");
    let catalog = declaring_catalog();
    let attributed = classify(&declared(&catalog, claimed)).expect("classified");
    assert_eq!(attributed.client, ClientKind::Host(host()));
    instance.shutdown().await.expect("shutdown");
}

fn refusal(fetched: Result<ManifestFetch, ClientError>) -> Option<String> {
    match fetched {
        Err(ClientError::Forbidden { error_key, .. }) => error_key,
        other => panic!("the manifest was not refused: {other:?}"),
    }
}

#[tokio::test]
async fn an_instance_that_does_not_serve_the_host_refuses_it_by_key() {
    let withheld = serving(HarnessScript::withheld()).await;
    assert_eq!(
        refusal(manifest(&withheld).await).as_deref(),
        Some(HOST_WITHHELD)
    );
    withheld.shutdown().await.expect("shutdown");

    let not_enabled = serving(HarnessScript::served(["governance"]).not_enabled_for_user()).await;
    assert_eq!(
        refusal(manifest(&not_enabled).await).as_deref(),
        Some(HOST_NOT_ENABLED_FOR_USER)
    );
    not_enabled.shutdown().await.expect("shutdown");
}
