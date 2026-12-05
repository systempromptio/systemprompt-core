use crate::consumer_fixture::fixture_with_metadata;
use systemprompt_identifiers::{HostId, HostProductId};
use systemprompt_marketplace::managed::ManagedError;
use systemprompt_marketplace::managed::consumer::PlanHost;
use systemprompt_models::bridge::host::{
    ConfigOwner, HookFamily, HostAppKind, HostCatalog, HostDescriptor, SkillLayout,
};
use systemprompt_models::feedback::EvaluatorClient;

#[tokio::test]
async fn every_host_plan_preserves_multiline_quoted_and_backslash_yaml_scalars() {
    let name = "Skill: \"quoted\"\nC:\\skills\\name";
    let description = "First line: \"quoted\"\nSecond line C:\\skills\\tools\t# literal";
    let fixture = fixture_with_metadata(Some((name, description))).await;
    for host in [
        EvaluatorClient::ClaudeCode,
        EvaluatorClient::ClaudeDesktop,
        EvaluatorClient::OpenCode,
        EvaluatorClient::Codex,
        EvaluatorClient::Hermes,
    ] {
        let plan = fixture
            .repo
            .consumer_installation_plan(
                &fixture.credential.credential,
                &fixture.request.resource_id,
                &fixture.request.publication_id,
                PlanHost {
                    client: host.clone(),
                    catalog: &HostCatalog::bridge_hosts(),
                },
            )
            .await
            .unwrap();
        let file = plan
            .runtime_files
            .iter()
            .find(|file| file.path == "SKILL.md")
            .unwrap();
        let text = std::str::from_utf8(&file.bytes).unwrap();
        let yaml = text
            .strip_prefix("---\n")
            .unwrap()
            .split_once("\n---\n")
            .unwrap()
            .0;
        let value: serde_json::Value = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(value["description"], description);
        let expected_name = match host {
            EvaluatorClient::Codex | EvaluatorClient::Hermes => name,
            _ => "skill",
        };
        assert_eq!(value["name"], expected_name);
        assert!(text.ends_with("# Skill\n"));
    }

    fixture.grant(false).await;
    let denied = fixture
        .repo
        .consumer_installation_plan(
            &fixture.credential.credential,
            &fixture.request.resource_id,
            &fixture.request.publication_id,
            PlanHost {
                client: EvaluatorClient::Codex,
                catalog: &HostCatalog::bridge_hosts(),
            },
        )
        .await
        .expect_err("a revoked consumer must not receive the publication plan");
    assert!(matches!(denied, ManagedError::Unavailable));

    fixture.grant(true).await;
    let restored = fixture
        .repo
        .consumer_installation_plan(
            &fixture.credential.credential,
            &fixture.request.resource_id,
            &fixture.request.publication_id,
            PlanHost {
                client: EvaluatorClient::Codex,
                catalog: &HostCatalog::bridge_hosts(),
            },
        )
        .await
        .expect("restoring the grant recovers the same publication plan");
    assert_eq!(restored.resource_id, fixture.request.resource_id);
    assert_eq!(restored.publication_id, fixture.request.publication_id);
    assert_eq!(restored.generation, fixture.request.generation);
    assert!(
        restored
            .runtime_files
            .iter()
            .any(|file| file.path == "SKILL.md")
    );
}

async fn rendered_skill_md(
    fixture: &crate::consumer_fixture::Fixture,
    host: &EvaluatorClient,
) -> String {
    let plan = fixture
        .repo
        .consumer_installation_plan(
            &fixture.credential.credential,
            &fixture.request.resource_id,
            &fixture.request.publication_id,
            PlanHost {
                client: host.clone(),
                catalog: &HostCatalog::bridge_hosts(),
            },
        )
        .await
        .unwrap();
    let file = plan
        .runtime_files
        .iter()
        .find(|file| file.path == "SKILL.md")
        .unwrap();
    String::from_utf8(file.bytes.clone()).unwrap()
}

#[tokio::test]
async fn claude_hosts_receive_the_authored_frontmatter_and_other_hosts_do_not() {
    let config: &[u8] = b"id: skill\nname: Skill\ndescription: d\nfile: SKILL.md\n\
        frontmatter:\n  allowed-tools:\n  - Read\n  title: platform owned\n  user-invocable: false\n";
    let fixture =
        crate::consumer_fixture::fixture_with_extra_files(&[("config.yaml", config)]).await;
    for host in [EvaluatorClient::ClaudeCode, EvaluatorClient::ClaudeDesktop] {
        assert_eq!(
            rendered_skill_md(&fixture, &host).await,
            "---\nname: \"skill\"\ndescription: \"d\"\nallowed-tools:\n- Read\nuser-invocable: false\n---\n\n# Skill\n"
        );
    }
    for host in [
        EvaluatorClient::OpenCode,
        EvaluatorClient::Codex,
        EvaluatorClient::Hermes,
    ] {
        let md = rendered_skill_md(&fixture, &host).await;
        assert!(!md.contains("allowed-tools"), "{host:?}: {md}");
    }

    let authored: &[u8] =
        b"---\nname: skill\ndescription: d\nargument-hint: \"[file]\"\n---\n# Skill";
    let bare = crate::consumer_fixture::fixture_with_extra_files(&[("SKILL.md", authored)]).await;
    assert_eq!(
        rendered_skill_md(&bare, &EvaluatorClient::ClaudeCode).await,
        "---\nname: \"skill\"\ndescription: \"\"\nargument-hint: '[file]'\n---\n\n# Skill\n"
    );
}

#[tokio::test]
async fn malformed_authored_frontmatter_fails_the_plan_instead_of_being_dropped() {
    let authored: &[u8] = b"---\nallowed-tools: [Read\n---\n# Skill";
    let fixture =
        crate::consumer_fixture::unplanned_fixture_with_extra_files(&[("SKILL.md", authored)])
            .await;
    let err = fixture
        .repo
        .consumer_installation_plan(
            &fixture.credential.credential,
            &fixture.request.resource_id,
            &fixture.request.publication_id,
            PlanHost {
                client: EvaluatorClient::ClaudeCode,
                catalog: &HostCatalog::bridge_hosts(),
            },
        )
        .await
        .expect_err("a SKILL.md whose frontmatter does not parse must not ship without it");
    assert!(matches!(err, ManagedError::Integrity), "{err:?}");
}

fn catalog_declaring(id: &str, skill_layout: SkillLayout) -> HostCatalog {
    HostCatalog::bridge_hosts()
        .with(HostDescriptor {
            id: HostId::new(id),
            product: HostProductId::new(id),
            app_kind: HostAppKind::CliTool,
            config_owner: ConfigOwner::Host,
            min_bridge_version: None,
            hook_family: HookFamily::HostOwned,
            skill_layout,
        })
        .expect("a host-owned id joins the bridge catalog")
}

#[tokio::test]
async fn a_host_owned_client_renders_the_layout_its_catalog_entry_declares() {
    let fixture = fixture_with_metadata(None).await;
    let host = EvaluatorClient::Host(HostId::new("fixture-host"));
    let claude = fixture
        .repo
        .consumer_installation_plan(
            &fixture.credential.credential,
            &fixture.request.resource_id,
            &fixture.request.publication_id,
            PlanHost {
                client: EvaluatorClient::ClaudeCode,
                catalog: &HostCatalog::bridge_hosts(),
            },
        )
        .await
        .unwrap();
    let declared = fixture
        .repo
        .consumer_installation_plan(
            &fixture.credential.credential,
            &fixture.request.resource_id,
            &fixture.request.publication_id,
            PlanHost {
                client: host.clone(),
                catalog: &catalog_declaring("fixture-host", SkillLayout::Claude),
            },
        )
        .await
        .unwrap();
    assert_eq!(declared.host, host);
    let files = |plan: &systemprompt_models::feedback::receipts::ConsumerInstallationPlan| {
        plan.runtime_files
            .iter()
            .map(|file| (file.path.clone(), file.bytes.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(files(&declared), files(&claude));
}

#[tokio::test]
async fn a_host_owned_client_outside_the_catalog_receives_no_plan() {
    let fixture = fixture_with_metadata(None).await;
    let err = fixture
        .repo
        .consumer_installation_plan(
            &fixture.credential.credential,
            &fixture.request.resource_id,
            &fixture.request.publication_id,
            PlanHost {
                client: EvaluatorClient::Host(HostId::new("fixture-host")),
                catalog: &HostCatalog::bridge_hosts(),
            },
        )
        .await
        .expect_err("a host the catalog does not declare has no skill layout");
    assert!(matches!(err, ManagedError::Invalid { .. }), "{err:?}");
}
