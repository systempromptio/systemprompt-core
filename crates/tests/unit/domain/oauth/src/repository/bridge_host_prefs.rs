// DB-backed bridge per-host preference tests (set_enabled + list-enabled).

use systemprompt_identifiers::{HostId, HostProductId};
use systemprompt_models::bridge::host::{
    ConfigOwner, HookFamily, HostAppKind, HostCatalog, HostDescriptor, HostKind, InstanceHosts,
};
use systemprompt_oauth::repository::{BridgeHostPrefsRepository, EnabledHostPrefs, HostPrefWrite};

fn harness() -> HostId {
    HostId::new("harness")
}

fn catalog() -> HostCatalog {
    HostCatalog::bridge_hosts()
        .with(HostDescriptor {
            id: harness(),
            product: HostProductId::new("harness"),
            app_kind: HostAppKind::CliTool,
            config_owner: ConfigOwner::Host,
            min_bridge_version: None,
            hook_family: HookFamily::HostOwned,
            skill_layout: systemprompt_models::bridge::host::SkillLayout::Claude,
        })
        .expect("the harness is not a bridge host")
}

fn hosts(enabled: &[HostId], opt_in: &[HostId]) -> InstanceHosts {
    InstanceHosts {
        enabled: enabled.to_vec(),
        opt_in: opt_in.iter().cloned().collect(),
        catalog: catalog(),
    }
}

fn instance() -> InstanceHosts {
    hosts(
        &[
            HostKind::ClaudeCode.id(),
            HostKind::ClaudeDesktop.id(),
            HostKind::OpenCode.id(),
        ],
        &[],
    )
}
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, seed_user_row, test_db_pool, unique_user_id,
};

#[tokio::test]
async fn set_enabled_then_list_enabled() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");

    let host_a = HostKind::ClaudeCode.id();
    let host_b = HostKind::CodexCli.id();

    repo.set_enabled(&user_id, &host_a, true, &instance())
        .await
        .expect("enable a");
    repo.set_enabled(&user_id, &host_b, false, &instance())
        .await
        .expect("disable b");

    let enabled = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert!(enabled.hosts.contains(&host_a));
    assert!(!enabled.hosts.contains(&host_b));
}

#[tokio::test]
async fn disabling_the_last_enabled_host_is_refused() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");

    let host = HostKind::Hermes.id();
    repo.set_enabled(&user_id, &host, true, &instance())
        .await
        .expect("enable");
    assert!(
        repo.get_enabled_prefs(&user_id)
            .await
            .expect("list")
            .hosts
            .contains(&host)
    );

    let outcome = repo
        .set_enabled(&user_id, &host, false, &instance())
        .await
        .expect("disable");
    assert_eq!(outcome, HostPrefWrite::WouldDisableAll);
    assert_eq!(
        repo.get_enabled_prefs(&user_id).await.expect("list").hosts,
        vec![host]
    );
}

#[tokio::test]
async fn disabling_one_host_with_no_rows_keeps_the_other_instance_hosts() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-norows");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");

    let outcome = repo
        .set_enabled(&user_id, &HostKind::OpenCode.id(), false, &instance())
        .await
        .expect("disable opencode");
    assert_eq!(outcome, HostPrefWrite::Written);
    let prefs = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert!(prefs.admits(&HostKind::ClaudeCode.id(), &instance()));
    assert!(prefs.admits(&HostKind::ClaudeDesktop.id(), &instance()));
    assert!(!prefs.admits(&HostKind::OpenCode.id(), &instance()));
}

#[tokio::test]
async fn disabling_the_only_instance_host_with_no_rows_is_refused() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-only");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");

    let outcome = repo
        .set_enabled(
            &user_id,
            &HostKind::ClaudeCode.id(),
            false,
            &hosts(&[HostKind::ClaudeCode.id()], &[]),
        )
        .await
        .expect("disable");
    assert_eq!(outcome, HostPrefWrite::WouldDisableAll);
    assert!(
        !repo
            .get_enabled_prefs(&user_id)
            .await
            .expect("list")
            .chose_default_hosts(&instance())
    );
}

#[tokio::test]
async fn a_host_that_configures_itself_does_not_stand_in_for_the_last_bridge_host() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-owned");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");
    let instance = hosts(&[HostKind::ClaudeCode.id(), harness()], &[]);

    let outcome = repo
        .set_enabled(&user_id, &HostKind::ClaudeCode.id(), false, &instance)
        .await
        .expect("disable with no rows");
    assert_eq!(
        outcome,
        HostPrefWrite::WouldDisableAll,
        "harness is a host the bridge never lists; it cannot be all that is left"
    );
    assert!(
        repo.get_enabled_prefs(&user_id)
            .await
            .expect("list")
            .hosts
            .is_empty(),
        "a refused write stores nothing"
    );

    for host in [HostKind::ClaudeCode.id(), harness()] {
        repo.set_enabled(&user_id, &host, true, &instance)
            .await
            .expect("enable");
    }
    let outcome = repo
        .set_enabled(&user_id, &HostKind::ClaudeCode.id(), false, &instance)
        .await
        .expect("disable with stored rows");
    assert_eq!(outcome, HostPrefWrite::WouldDisableAll);

    let outcome = repo
        .set_enabled(&user_id, &harness(), false, &instance)
        .await
        .expect("disable harness");
    assert_eq!(
        outcome,
        HostPrefWrite::Written,
        "a bridge-configured host remains, so harness may be switched off"
    );
    assert_eq!(
        repo.get_enabled_prefs(&user_id).await.expect("list").hosts,
        vec![HostKind::ClaudeCode.id()]
    );
}

#[tokio::test]
async fn disabling_one_bridge_host_with_no_rows_records_no_row_for_harness() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-owned-rest");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");
    let instance = hosts(
        &[
            HostKind::ClaudeCode.id(),
            HostKind::OpenCode.id(),
            harness(),
        ],
        &[],
    );

    let outcome = repo
        .set_enabled(&user_id, &HostKind::OpenCode.id(), false, &instance)
        .await
        .expect("disable opencode");
    assert_eq!(outcome, HostPrefWrite::Written);
    let prefs = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert_eq!(
        prefs.hosts,
        vec![HostKind::ClaudeCode.id()],
        "only the other bridge-configured hosts are recorded"
    );
    assert!(prefs.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(!prefs.admits(&HostKind::OpenCode.id(), &instance));
    assert!(
        !prefs.admits(&harness(), &instance),
        "a bridge-host write never switches on a host that configures itself"
    );
}

#[tokio::test]
async fn enabling_harness_with_no_rows_keeps_every_bridge_host() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-owned-first");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");
    let instance = hosts(
        &[
            HostKind::ClaudeCode.id(),
            HostKind::OpenCode.id(),
            harness(),
        ],
        &[],
    );

    let untouched = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert!(untouched.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(untouched.admits(&HostKind::OpenCode.id(), &instance));
    assert!(
        !untouched.admits(&harness(), &instance),
        "a host that configures itself is enabled only by its own row"
    );

    let outcome = repo
        .set_enabled(&user_id, &harness(), true, &instance)
        .await
        .expect("enable harness");
    assert_eq!(outcome, HostPrefWrite::Written);
    let prefs = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert_eq!(prefs.hosts, vec![harness()]);
    assert!(
        !prefs.chose_default_hosts(&instance),
        "a harness row is not a choice among the hosts the bridge configures"
    );
    assert!(prefs.admits(&harness(), &instance));
    assert!(
        prefs.admits(&HostKind::ClaudeCode.id(), &instance),
        "enabling harness first switches no bridge host off"
    );
    assert!(prefs.admits(&HostKind::OpenCode.id(), &instance));
}

#[tokio::test]
async fn disabling_harness_is_never_the_last_host_and_touches_no_bridge_row() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-owned-off");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");
    let instance = hosts(
        &[
            HostKind::ClaudeCode.id(),
            HostKind::OpenCode.id(),
            harness(),
        ],
        &[],
    );

    repo.set_enabled(&user_id, &harness(), true, &instance)
        .await
        .expect("enable harness");
    let outcome = repo
        .set_enabled(&user_id, &harness(), false, &instance)
        .await
        .expect("disable harness");
    assert_eq!(
        outcome,
        HostPrefWrite::Written,
        "the guard is about bridge-configured hosts; harness being the only stored row does not \
         trip it"
    );
    let prefs = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert!(
        prefs.hosts.is_empty(),
        "no bridge-configured host was recorded on the way: {prefs:?}"
    );
    assert!(!prefs.admits(&harness(), &instance));
    assert!(prefs.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(prefs.admits(&HostKind::OpenCode.id(), &instance));

    repo.set_enabled(&user_id, &harness(), true, &instance)
        .await
        .expect("enable harness again");
    repo.set_enabled(&user_id, &HostKind::OpenCode.id(), false, &instance)
        .await
        .expect("disable one bridge host");
    let outcome = repo
        .set_enabled(&user_id, &HostKind::ClaudeCode.id(), false, &instance)
        .await
        .expect("disable the last bridge host");
    assert_eq!(
        outcome,
        HostPrefWrite::WouldDisableAll,
        "an enabled harness row does not stand in for the last bridge-configured host"
    );
    let prefs = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert_eq!(prefs.hosts, vec![HostKind::ClaudeCode.id(), harness()]);
}

#[test]
fn harness_and_bridge_host_preferences_are_independent_sets() {
    let instance = hosts(
        &[
            HostKind::ClaudeCode.id(),
            HostKind::OpenCode.id(),
            harness(),
        ],
        &[],
    );
    let harness_only = EnabledHostPrefs {
        hosts: vec![harness()],
        unknown_enabled_row: false,
    };
    assert!(!harness_only.chose_default_hosts(&instance));
    assert!(harness_only.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(harness_only.admits(&HostKind::OpenCode.id(), &instance));
    assert!(harness_only.admits(&harness(), &instance));

    let one_bridge_host = EnabledHostPrefs {
        hosts: vec![HostKind::OpenCode.id()],
        unknown_enabled_row: false,
    };
    assert!(one_bridge_host.chose_default_hosts(&instance));
    assert!(!one_bridge_host.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(
        !one_bridge_host.admits(&harness(), &instance),
        "choosing among bridge hosts neither enables nor disables harness"
    );

    let unreadable = EnabledHostPrefs {
        hosts: Vec::new(),
        unknown_enabled_row: true,
    };
    assert!(!unreadable.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(!unreadable.admits(&harness(), &instance));
}

#[tokio::test]
async fn list_enabled_empty_for_unknown_user() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-unknown");
    let enabled = repo.get_enabled_prefs(&user_id).await.expect("list");
    assert!(enabled.hosts.is_empty());
    assert!(!enabled.chose_default_hosts(&instance()));
}

#[tokio::test]
async fn model_protocols_set_load_and_clear() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-mp");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");

    let host = HostKind::ClaudeDesktop.id();

    // Absent override: not present in the loaded map.
    assert!(
        repo.load_model_protocols(&user_id)
            .await
            .expect("load")
            .is_empty()
    );

    // Set a concrete list.
    repo.set_model_protocols(&user_id, &host, Some(&["anthropic".to_owned()]))
        .await
        .expect("set list");
    let loaded = repo.load_model_protocols(&user_id).await.expect("load");
    assert_eq!(loaded, vec![(host.clone(), vec!["anthropic".to_owned()])]);

    // Empty list means "all models" — still a present override (distinct from
    // absent).
    repo.set_model_protocols(&user_id, &host, Some(&[]))
        .await
        .expect("set all");
    let loaded = repo.load_model_protocols(&user_id).await.expect("load");
    assert_eq!(loaded, vec![(host.clone(), Vec::<String>::new())]);

    // Clearing removes the row entirely.
    repo.set_model_protocols(&user_id, &host, None)
        .await
        .expect("clear");
    assert!(
        repo.load_model_protocols(&user_id)
            .await
            .expect("load")
            .is_empty()
    );
}

#[tokio::test]
async fn model_protocols_do_not_perturb_enabled_state() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-iso");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");

    let host = HostKind::OpenCode.id();

    // Setting a model filter must not create an enable-pref row (which would
    // flip the "no rows means all hosts enabled" heuristic).
    repo.set_model_protocols(&user_id, &host, Some(&["openai-chat".to_owned()]))
        .await
        .expect("set filter");
    assert!(
        !repo
            .get_enabled_prefs(&user_id)
            .await
            .expect("list")
            .chose_default_hosts(&instance()),
        "model-filter override must not register an enable-state row"
    );
}

#[tokio::test]
async fn a_malformed_host_id_is_refused_by_the_schema_and_valid_rows_still_read() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-unknown-host");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");

    let refused_enable = sqlx::query(
        "INSERT INTO bridge_user_host_prefs (user_id, host_id, enabled) VALUES ($1, 'Not A Host', true)",
    )
    .bind(user_id.as_str())
    .execute(pool.write_pool().as_ref())
    .await
    .expect_err("a host id outside the id format must be refused");
    assert!(
        refused_enable
            .as_database_error()
            .is_some_and(|e| e.is_check_violation()),
        "expected a check violation, got {refused_enable}"
    );

    let refused_model = sqlx::query(
        "INSERT INTO bridge_user_host_model_prefs (user_id, host_id, model_protocols) \
         VALUES ($1, 'Not A Host', ARRAY['anthropic'])",
    )
    .bind(user_id.as_str())
    .execute(pool.write_pool().as_ref())
    .await
    .expect_err("a model pref for a host id outside the id format must be refused");
    assert!(
        refused_model
            .as_database_error()
            .is_some_and(|e| e.is_check_violation()),
        "expected a check violation, got {refused_model}"
    );

    let untouched = repo
        .get_enabled_prefs(&user_id)
        .await
        .expect("read after refused inserts");
    assert!(untouched.hosts.is_empty());
    assert!(!untouched.chose_default_hosts(&instance()));

    sqlx::query(
        "INSERT INTO bridge_user_host_prefs (user_id, host_id, enabled) \
         VALUES ($1, 'claude-code', true)",
    )
    .bind(user_id.as_str())
    .execute(pool.write_pool().as_ref())
    .await
    .expect("insert a valid host id");

    let enabled = repo
        .get_enabled_prefs(&user_id)
        .await
        .expect("read valid rows");
    assert!(enabled.chose_default_hosts(&instance()));
    assert!(enabled.admits(&HostKind::ClaudeCode.id(), &instance()));
    assert!(!enabled.admits(&HostKind::OpenCode.id(), &instance()));
}

#[test]
fn an_opt_in_host_reaches_only_a_user_who_turned_it_on() {
    let instance = hosts(
        &[HostKind::ClaudeCode.id(), HostKind::OpenCode.id()],
        &[HostKind::ClaudeCode.id()],
    );
    let untouched = EnabledHostPrefs::default();
    assert!(!untouched.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(untouched.admits(&HostKind::OpenCode.id(), &instance));

    let opted_in = EnabledHostPrefs {
        hosts: vec![HostKind::ClaudeCode.id()],
        unknown_enabled_row: false,
    };
    assert!(opted_in.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(
        opted_in.admits(&HostKind::OpenCode.id(), &instance),
        "turning on an opt-in host is not a choice among the default hosts"
    );
}

#[tokio::test]
async fn enabling_an_opt_in_host_keeps_every_default_host() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = BridgeHostPrefsRepository::new(&pool);
    let user_id = unique_user_id("bhp-optin");
    seed_user_row(
        &pool,
        &user_id,
        &format!("{}@bhp.invalid", user_id.as_str()),
    )
    .await
    .expect("seed user");
    let instance = hosts(
        &[
            HostKind::ClaudeCode.id(),
            HostKind::OpenCode.id(),
            HostKind::OpenCodeCli.id(),
        ],
        &[HostKind::ClaudeCode.id()],
    );

    repo.set_enabled(&user_id, &HostKind::ClaudeCode.id(), true, &instance)
        .await
        .expect("opt in");
    let prefs = repo.get_enabled_prefs(&user_id).await.expect("read");
    assert!(prefs.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(prefs.admits(&HostKind::OpenCode.id(), &instance));
    assert!(prefs.admits(&HostKind::OpenCodeCli.id(), &instance));

    repo.set_enabled(&user_id, &HostKind::OpenCode.id(), false, &instance)
        .await
        .expect("disable a default host");
    let prefs = repo.get_enabled_prefs(&user_id).await.expect("read");
    assert!(prefs.admits(&HostKind::ClaudeCode.id(), &instance));
    assert!(!prefs.admits(&HostKind::OpenCode.id(), &instance));
    assert!(
        prefs.admits(&HostKind::OpenCodeCli.id(), &instance),
        "the other default hosts are recorded when the first is disabled"
    );
}
