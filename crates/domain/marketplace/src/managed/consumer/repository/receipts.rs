//! Recording device-authenticated installation receipts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{InstallationReceiptId, UserId};
use systemprompt_models::bridge::host::HostCatalog;
use systemprompt_models::feedback::receipts::{
    ConsumerReceiptRequest, ConsumerReceiptResponse, ReceiptAcknowledgement,
};

use super::credentials;
use crate::managed::consumer::plan::runtime_files;
use crate::managed::consumer::receipts::{installed_files, verify_readback, verify_runtime_files};
use crate::managed::consumer::{host_key, skill_layout};
use crate::managed::{ManagedError, ManagedRepository, Result};

impl ManagedRepository {
    pub async fn record_consumer_receipt(
        &self,
        credential: &str,
        request: &ConsumerReceiptRequest,
        hosts: &HostCatalog,
    ) -> Result<ConsumerReceiptResponse> {
        self.authenticate_consumer_device(credential).await?;
        let layout = skill_layout(&request.host, hosts)?;
        let publication = sqlx::query!("SELECT owner_id,resource_id,revision_id,generation,bundle_digest FROM managed_publications WHERE id=$1", request.publication_id as _)
            .fetch_optional(&self.pool).await?.ok_or(ManagedError::Unavailable)?;
        if publication.resource_id != request.resource_id.as_str()
            || publication.revision_id.as_deref() != Some(request.revision_id.as_str())
            || publication.generation != request.generation
            || publication.bundle_digest.as_deref() != Some(request.bundle_digest.as_str())
        {
            return Err(ManagedError::Integrity);
        }
        let owner = UserId::new(publication.owner_id);
        let bundle = self
            .get_revision_bundle(&owner, &request.revision_id)
            .await?;
        verify_readback(&bundle, request)?;
        let key = sqlx::query_scalar!(
            "SELECT resource_key FROM managed_resources WHERE id=$1",
            request.resource_id as _
        )
        .fetch_one(&self.pool)
        .await?;
        let expected_runtime = runtime_files(&bundle, layout, &key)?;
        verify_runtime_files(request, &expected_runtime)?;
        let mut tx = self.pool.begin().await?;
        let identity = credentials::authenticate(&mut tx, credential).await?;
        credentials::require_grant(&mut tx, &owner, &request.resource_id, &identity.consumer_id)
            .await?;
        let mut normalized = request.clone();
        normalized.runtime_files.sort_by(|a, b| a.path.cmp(&b.path));
        normalized
            .files
            .sort_by(|a, b| (&a.revision_id, &a.path).cmp(&(&b.revision_id, &b.path)));
        let evidence = serde_json::to_value(&normalized)?;
        let manifest = serde_json::to_value(installed_files(&normalized)?)?;
        let id = InstallationReceiptId::generate();
        let host = host_key(&request.host);
        let verified = request.fully_verified();
        let inserted = sqlx::query!("INSERT INTO managed_installation_receipts(id,owner_id,installation_id,publication_id,resource_id,generation,bundle_digest,installed_manifest,client_evidence,consumer_id,device_id,host,consumer_evidence,fully_verified) VALUES($1,$2,$3,$4,$5,$6,$7,$8,'{}'::jsonb,$9,$10,$11,$12,$13) ON CONFLICT DO NOTHING", id as _, owner as _, request.installation_id as _, request.publication_id as _, request.resource_id as _, request.generation, request.bundle_digest as _, manifest, identity.consumer_id as _, identity.device_id as _, host, evidence, verified)
            .execute(&mut *tx).await?.rows_affected() == 1;
        let row = sqlx::query!("SELECT id,consumer_evidence,verified_at,fully_verified FROM managed_installation_receipts WHERE consumer_id=$1 AND device_id=$2 AND host=$3 AND installation_id=$4 AND publication_id=$5", identity.consumer_id as _, identity.device_id as _, host, request.installation_id as _, request.publication_id as _)
            .fetch_optional(&mut *tx).await?.ok_or_else(|| ManagedError::Conflict { reason: "Installation identity belongs to different immutable evidence" })?;
        if row.consumer_evidence.as_ref() != Some(&evidence) {
            return Err(ManagedError::Conflict {
                reason: "Receipt retry conflicts with immutable readback evidence",
            });
        }
        tx.commit().await?;
        Ok(ConsumerReceiptResponse {
            receipt_id: InstallationReceiptId::new(row.id),
            acknowledgement: if inserted {
                ReceiptAcknowledgement::Accepted
            } else {
                ReceiptAcknowledgement::IdenticalRetry
            },
            acknowledged_at: row.verified_at,
            fully_verified: row.fully_verified.unwrap_or(false),
        })
    }

    pub async fn consumer_receipt_resource(
        &self,
        credential: &str,
        receipt: &InstallationReceiptId,
    ) -> Result<systemprompt_identifiers::ManagedResourceId> {
        let identity = self.authenticate_consumer_device(credential).await?;
        let row = sqlx::query!("SELECT resource_id FROM managed_installation_receipts WHERE id=$1 AND consumer_id=$2 AND device_id=$3", receipt as _, identity.consumer_id as _, identity.device_id as _)
            .fetch_optional(&self.pool).await?.ok_or(ManagedError::Unavailable)?;
        Ok(systemprompt_identifiers::ManagedResourceId::new(
            row.resource_id,
        ))
    }
}
