use chrono::Utc;
use sqlx::PgPool;
use std::collections::BTreeMap;
use systemprompt_extension::bridge_catalog::IssuedConsumerCredential;
use systemprompt_identifiers::{ConsumerInstallationId, DeviceCertId, NativeSessionId, UserId};
use systemprompt_marketplace::managed::consumer::PlanHost;
use systemprompt_marketplace::managed::{
    AssetDigest, AssetFile, ManagedRepository, NewResource, NewRevision, PublicationAction,
    PublicationRequest, ResourceKind, RevisionFiles, SnapshotProvenance, SourceSpec,
};
use systemprompt_models::feedback::receipts::{
    ConsumerReceiptRequest, FileReadback, ReadbackStatus, SessionBindingRequest,
};
use systemprompt_models::feedback::{ContentDigest, EvaluatorClient};
use systemprompt_test_fixtures::{ensure_test_bootstrap, seed_user_row, test_db_pool};

pub struct Fixture {
    pub repo: ManagedRepository,
    pub pool: PgPool,
    pub owner: UserId,
    pub consumer: UserId,
    pub cert: DeviceCertId,
    pub credential: IssuedConsumerCredential,
    pub request: ConsumerReceiptRequest,
}

pub async fn fixture() -> Fixture {
    fixture_with_metadata(None).await
}

pub async fn fixture_with_metadata(metadata: Option<(&str, &str)>) -> Fixture {
    fixture_with(metadata, &[], true).await
}

pub async fn fixture_with_extra_files(extra: &[(&str, &[u8])]) -> Fixture {
    fixture_with(None, extra, true).await
}

pub async fn unplanned_fixture_with_extra_files(extra: &[(&str, &[u8])]) -> Fixture {
    fixture_with(None, extra, false).await
}

async fn fixture_with(
    metadata: Option<(&str, &str)>,
    extra: &[(&str, &[u8])],
    plan_runtime_files: bool,
) -> Fixture {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let pool = db.write_pool().as_ref().clone();
    let owner = UserId::new(uuid::Uuid::new_v4().to_string());
    let consumer = UserId::new(uuid::Uuid::new_v4().to_string());
    seed_user_row(&db, &owner, &format!("{owner}@consumer-test.invalid"))
        .await
        .expect("publisher");
    seed_user_row(&db, &consumer, &format!("{consumer}@consumer-test.invalid"))
        .await
        .expect("consumer");
    let cert = DeviceCertId::generate();
    sqlx::query!("INSERT INTO user_device_certs(id,user_id,fingerprint,label) VALUES($1,$2,$3,'consumer test')", cert.as_str(), consumer.as_str(), cert.as_str()).execute(&pool).await.expect("enrolled device");
    let repo = ManagedRepository::new(&db);
    let source = repo
        .register_source(&owner, "authoring", &SourceSpec::Managed)
        .await
        .expect("source");
    let snapshot = repo
        .capture_snapshot(
            &owner,
            &source,
            &SnapshotProvenance {
                source_kind: "managed".to_owned(),
                commit: None,
                tree_digest: AssetDigest::of(b"tree"),
                importer_version: "test".to_owned(),
            },
        )
        .await
        .expect("snapshot");
    let resource = repo
        .bind_resource(
            &owner,
            &NewResource {
                source_id: source,
                upstream_key: "skill".to_owned(),
                kind: ResourceKind::Skill,
                resource_key: "skill".to_owned(),
            },
        )
        .await
        .expect("resource");
    let mut files = RevisionFiles(BTreeMap::from([
        (
            "SKILL.md".to_owned(),
            AssetFile {
                bytes: b"# Skill".to_vec(),
                media_type: "text/markdown".to_owned(),
                executable: false,
            },
        ),
        (
            "run.sh".to_owned(),
            AssetFile {
                bytes: b"true".to_vec(),
                media_type: "text/plain".to_owned(),
                executable: true,
            },
        ),
    ]));
    for (path, bytes) in extra {
        files.0.insert(
            (*path).to_owned(),
            AssetFile {
                bytes: bytes.to_vec(),
                media_type: "text/plain".to_owned(),
                executable: false,
            },
        );
    }
    if let Some((name, description)) = metadata {
        files.0.insert("config.yaml".to_owned(), AssetFile {
            bytes: serde_json::to_vec(&serde_json::json!({"id":"skill","name":name,"description":description,"file":"SKILL.md"})).unwrap(),
            media_type: "application/yaml".to_owned(),
            executable: false,
        });
    }
    let revision = repo
        .create_revision(
            &owner,
            &NewRevision {
                resource_id: resource.clone(),
                snapshot_id: snapshot,
                parent_id: None,
                files,
                dependencies: BTreeMap::new(),
                rationale: "test".to_owned(),
            },
        )
        .await
        .expect("revision");
    let publication = repo
        .review_and_publish(
            &owner,
            &owner,
            &PublicationRequest {
                resource_id: resource.clone(),
                revision_id: Some(revision.clone()),
                action: PublicationAction::InitialAdoption,
                expected_generation: 0,
                operation_key: "initial".to_owned(),
                comparison_evidence: systemprompt_marketplace::managed::ComparisonEvidence::default(
                ),
                limitations: String::new(),
                cohort: None,
            },
        )
        .await
        .expect("publication");
    let bundle = repo
        .get_revision_bundle(&owner, &revision)
        .await
        .expect("bundle");
    let files = bundle
        .revisions
        .iter()
        .flat_map(|(revision_id, manifest)| {
            manifest
                .files
                .iter()
                .map(move |(path, entry)| FileReadback {
                    revision_id: revision_id.clone(),
                    path: path.clone(),
                    digest: ContentDigest::try_from(entry.digest.as_str().to_owned()).unwrap(),
                    bytes: entry.bytes,
                    executable: entry.executable,
                    content_check: ReadbackStatus::Verified,
                    mode_check: ReadbackStatus::Verified,
                })
        })
        .collect();
    let mut request = ConsumerReceiptRequest {
        installation_id: ConsumerInstallationId::generate(),
        publication_id: publication.publication_id,
        resource_id: resource,
        revision_id: revision,
        generation: 1,
        bundle_digest: ContentDigest::try_from(bundle.digest().unwrap().as_str().to_owned())
            .unwrap(),
        host: EvaluatorClient::Codex,
        observed_at: Utc::now(),
        files,
        runtime_files: Vec::new(),
    };
    let credential = repo
        .issue_consumer_credential(&cert)
        .await
        .expect("credential");
    repo.set_consumer_grant(&owner, &request.resource_id, &consumer, true)
        .await
        .expect("grant");
    if plan_runtime_files {
        let plan = repo
            .consumer_installation_plan(
                &credential.credential,
                &request.resource_id,
                &request.publication_id,
                PlanHost {
                    client: request.host.clone(),
                    catalog: &systemprompt_models::bridge::host::HostCatalog::bridge_hosts(),
                },
            )
            .await
            .expect("installation plan");
        request.runtime_files = plan
            .runtime_files
            .iter()
            .map(
                |file| systemprompt_models::feedback::receipts::RuntimeFileReadback {
                    path: file.path.clone(),
                    digest: ContentDigest::of(&file.bytes),
                    bytes: file.bytes.len() as u64,
                    executable: file.executable,
                    content_check: ReadbackStatus::Verified,
                    mode_check: ReadbackStatus::Verified,
                },
            )
            .collect();
    }
    Fixture {
        repo,
        pool,
        owner,
        consumer,
        cert,
        credential,
        request,
    }
}

impl Fixture {
    pub async fn receipt_binding(&self) -> SessionBindingRequest {
        let receipt = self
            .repo
            .record_consumer_receipt(
                &self.credential.credential,
                &self.request,
                &systemprompt_models::bridge::host::HostCatalog::bridge_hosts(),
            )
            .await
            .expect("receipt");
        SessionBindingRequest {
            receipt_id: receipt.receipt_id,
            host: self.request.host.clone(),
            session_id: NativeSessionId::new("session"),
        }
    }

    pub async fn grant(&self, enabled: bool) {
        self.repo
            .set_consumer_grant(
                &self.owner,
                &self.request.resource_id,
                &self.consumer,
                enabled,
            )
            .await
            .expect("grant change");
    }
}
