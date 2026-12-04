//! Cross-resource reads for admin reporting: every reviewed generation of an
//! owner's resources with the distribution and receipts it earned, every
//! resource's installation coverage, and the verified installs of resources
//! of one kind across owners.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{
    ManagedResourceId, PublicationId, PublicationReviewId, ResourceRevisionId, UserId,
};

use super::{ManagedRepository, ResourceKind};
use crate::inventory::InstallationCoverage;
use crate::managed::Result;

/// One reviewed generation of one resource.
///
/// `distribution_status` is the
/// delivery's status, else `distributed` once the outbox delivered it, else
/// `approved`; `provenance_hash` is the reviewer's composed (or bundle)
/// content hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationLifecycle {
    pub resource_id: ManagedResourceId,
    pub resource_key: String,
    pub publication_id: PublicationId,
    pub review_id: PublicationReviewId,
    pub generation: i64,
    pub action: String,
    pub revision_id: Option<ResourceRevisionId>,
    pub bundle_digest: Option<String>,
    pub reviewer_id: UserId,
    pub limitations: String,
    pub distribution_status: String,
    pub installation_receipts: i64,
    pub provenance_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResourceCoverage {
    pub resource_id: ManagedResourceId,
    pub resource_key: String,
    pub coverage: InstallationCoverage,
}

/// One fully verified installation receipt with a consumer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedInstall {
    pub resource_key: String,
    pub consumer_id: UserId,
    pub host: Option<String>,
    pub verified_at: DateTime<Utc>,
}

impl ManagedRepository {
    pub async fn list_publication_lifecycle(
        &self,
        owner: &UserId,
    ) -> Result<Vec<PublicationLifecycle>> {
        Ok(sqlx::query_as!(
            PublicationLifecycle,
            r#"
            SELECT m.id AS "resource_id: ManagedResourceId", m.resource_key,
                   p.id AS "publication_id: PublicationId",
                   p.review_id AS "review_id: PublicationReviewId",
                   p.generation, p.action,
                   p.revision_id AS "revision_id: ResourceRevisionId",
                   p.bundle_digest,
                   r.reviewer_id AS "reviewer_id: UserId",
                   r.limitations,
                   COALESCE(d.status, CASE WHEN o.delivered_at IS NOT NULL THEN 'distributed'
                       ELSE 'approved' END) AS "distribution_status!",
                   COUNT(i.id)::bigint AS "installation_receipts!",
                   COALESCE(r.comparison_evidence->>'composed_hash',
                       r.comparison_evidence->>'bundle_content_hash') AS provenance_hash
            FROM managed_publications p
            JOIN managed_resources m ON m.id = p.resource_id
            JOIN managed_publication_reviews r ON r.id = p.review_id
            LEFT JOIN managed_distribution_outbox o ON o.publication_id = p.id
            LEFT JOIN managed_distribution_deliveries d ON d.outbox_id = o.id
            LEFT JOIN managed_installation_receipts i ON i.publication_id = p.id
            WHERE p.owner_id = $1
            GROUP BY m.id, m.resource_key, p.id, p.review_id, p.generation, p.action,
                     p.revision_id, p.bundle_digest, r.reviewer_id, r.limitations,
                     r.comparison_evidence, d.status, o.delivered_at
            ORDER BY m.resource_key ASC, p.generation DESC, p.created_at DESC
            "#,
            owner as _
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn list_installation_coverage(
        &self,
        owner: &UserId,
    ) -> Result<Vec<ResourceCoverage>> {
        let rows = sqlx::query!(
            r#"
            SELECT c.resource_id AS "resource_id: ManagedResourceId", m.resource_key, c.body
            FROM managed_installation_coverage c
            JOIN managed_resources m ON m.owner_id = c.owner_id AND m.id = c.resource_id
            WHERE c.owner_id = $1
            ORDER BY m.resource_key
            "#,
            owner as _
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(ResourceCoverage {
                    resource_id: row.resource_id,
                    resource_key: row.resource_key,
                    coverage: serde_json::from_value(row.body)?,
                })
            })
            .collect()
    }

    pub async fn list_verified_installs(
        &self,
        kind: ResourceKind,
        resource_keys: &[String],
    ) -> Result<Vec<VerifiedInstall>> {
        Ok(sqlx::query_as!(
            VerifiedInstall,
            r#"
            SELECT m.resource_key, r.consumer_id AS "consumer_id!: UserId", r.host, r.verified_at
            FROM managed_resources m
            JOIN managed_installation_receipts r ON r.resource_id = m.id
            WHERE m.kind = $1 AND m.resource_key = ANY($2)
              AND r.fully_verified AND r.consumer_id IS NOT NULL
            ORDER BY m.resource_key, r.verified_at DESC
            "#,
            kind.as_str(),
            resource_keys
        )
        .fetch_all(&self.pool)
        .await?)
    }
}
