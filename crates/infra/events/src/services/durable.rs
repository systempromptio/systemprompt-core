//! Transactional facts carried alongside existing SSE payloads in the outbox.
//!
//! Each row has one durable consumer. Processing holds a row lock and exposes
//! the same transaction for projection writes and acknowledgement. Dropping a
//! delivery rolls it back. Consumers must poll pending rows after notification
//! loss; SSE itself retains its live-only delivery semantics. A bridge must run
//! on the emitting instance to deliver transactionally appended SSE events.
//!
//! [`SseEvent::FactOnly`] appends a fact with no live frame: the row is
//! stored on the `fact` channel with a null payload, and the bridge skips it
//! on the origin and on every replica, so only its durable consumer sees it.
//!
//! [`DurableOutbox::append_in_order_on`] names the aggregate a fact belongs
//! to: its rows are numbered in the appending transaction and a claim hands
//! out a row only when no earlier row of the same aggregate is pending or
//! claimed. Rows without an aggregate keep `created_at, id` order.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use systemprompt_identifiers::{Actor, EventOutboxId, InstanceId, OutboxAggregateKey};
use systemprompt_models::{A2AEvent, AgUiEvent, AnalyticsEvent, SystemEvent};

pub use super::durable_batch::DeliveryBatch;
pub use super::repository::durable::OutboxBacklog;
use super::repository::durable::{
    DurableOutboxRepository, DurableRow, FactRow, ReplayQuery, ReplayRow,
};
use super::routing::OutboxChannel;
use super::topics::TopicEvent;

#[derive(Debug, thiserror::Error)]
pub enum DurableEventError {
    #[error("durable event consumer and kind must be nonempty and version must be positive")]
    InvalidContract,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Serialization(#[from] serde_json::Error),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReportingFact<T> {
    pub consumer: String,
    pub kind: String,
    pub version: u32,
    pub data: T,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportingFactRaw {
    pub kind: String,
    pub version: u32,
    // JSON: the fact body is decoded by the consumer that owns the kind.
    pub data: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxReplayWindow {
    pub since: chrono::DateTime<chrono::Utc>,
    pub until: chrono::DateTime<chrono::Utc>,
    pub limit: i64,
    pub after: Option<EventOutboxId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReplayItem {
    pub id: EventOutboxId,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub fact: ReportingFactRaw,
}

impl From<ReplayRow> for ReplayItem {
    fn from(row: ReplayRow) -> Self {
        Self {
            id: row.id,
            created_at: row.created_at,
            fact: row.fact.0,
        }
    }
}

#[derive(Debug)]
pub enum SseEvent<'a> {
    AgUi(&'a AgUiEvent),
    A2A(&'a A2AEvent),
    System(&'a SystemEvent),
    Analytics(&'a AnalyticsEvent),
    Topic(&'a TopicEvent),
    FactOnly,
}

impl SseEvent<'_> {
    // JSON: the existing SSE channel determines the wire payload type.
    fn encode(&self) -> Result<(OutboxChannel, serde_json::Value), serde_json::Error> {
        Ok(match self {
            Self::AgUi(event) => (OutboxChannel::AgUi, serde_json::to_value(event)?),
            Self::A2A(event) => (OutboxChannel::A2A, serde_json::to_value(event)?),
            Self::System(event) => (OutboxChannel::System, serde_json::to_value(event)?),
            Self::Analytics(event) => (OutboxChannel::Analytics, serde_json::to_value(event)?),
            Self::Topic(event) => (OutboxChannel::Topic, serde_json::to_value(event)?),
            Self::FactOnly => (OutboxChannel::Fact, serde_json::Value::Null),
        })
    }
}

/// One outbox append: the acting principal, the live frame and the durable
/// fact.
#[derive(Debug)]
pub struct OutboxAppend<'a, T> {
    pub actor: &'a Actor,
    pub event: SseEvent<'a>,
    pub fact: &'a ReportingFact<T>,
}

#[derive(Debug, Clone)]
pub struct DurableOutbox {
    pool: PgPool,
    instance_id: InstanceId,
}

impl DurableOutbox {
    pub const fn new(pool: PgPool, instance_id: InstanceId) -> Self {
        Self { pool, instance_id }
    }

    pub async fn purge_processed_before(
        &self,
        cutoff: chrono::DateTime<chrono::Utc>,
        batch: i64,
    ) -> Result<u64, sqlx::Error> {
        DurableOutboxRepository::purge_processed_before(&self.pool, cutoff, batch).await
    }

    pub async fn append<T: Serialize + Sync>(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        actor: &Actor,
        event: SseEvent<'_>,
        fact: &ReportingFact<T>,
    ) -> Result<EventOutboxId, DurableEventError> {
        self.append_on(tx.as_mut(), actor, event, fact).await
    }

    pub async fn append_on<T: Serialize + Sync>(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        event: SseEvent<'_>,
        fact: &ReportingFact<T>,
    ) -> Result<EventOutboxId, DurableEventError> {
        self.insert(conn, OutboxAppend { actor, event, fact }, None)
            .await
    }

    pub async fn append_in_order_on<T: Serialize + Sync>(
        &self,
        conn: &mut PgConnection,
        append: OutboxAppend<'_, T>,
        aggregate: &OutboxAggregateKey,
    ) -> Result<EventOutboxId, DurableEventError> {
        self.insert(conn, append, Some(aggregate)).await
    }

    async fn insert<T: Serialize + Sync>(
        &self,
        conn: &mut PgConnection,
        OutboxAppend { actor, event, fact }: OutboxAppend<'_, T>,
        aggregate: Option<&OutboxAggregateKey>,
    ) -> Result<EventOutboxId, DurableEventError> {
        if fact.consumer.trim().is_empty() || fact.kind.trim().is_empty() || fact.version == 0 {
            return Err(DurableEventError::InvalidContract);
        }
        let (channel, payload) = event.encode()?;
        let id = EventOutboxId::generate();
        DurableOutboxRepository::insert(
            conn,
            DurableRow {
                id: &id,
                channel,
                actor,
                origin: &self.instance_id,
                consumer: &fact.consumer,
                payload,
                fact: serde_json::to_value(fact)?,
                aggregate,
            },
        )
        .await?;
        Ok(id)
    }
}

/// Claim-only side of the outbox: a consumer never appends, so it carries no
/// emitting instance identity.
#[derive(Debug, Clone)]
pub struct OutboxConsumer {
    pool: PgPool,
}

impl OutboxConsumer {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn claim_batch(
        &self,
        consumer: &str,
        limit: i64,
        skipped: &[EventOutboxId],
    ) -> Result<Option<DeliveryBatch>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let rows = DurableOutboxRepository::claim_batch(&mut tx, consumer, limit, skipped).await?;
        if rows.is_empty() {
            tx.rollback().await?;
            return Ok(None);
        }
        Ok(Some(DeliveryBatch::new(tx, rows)))
    }

    pub async fn pending(&self, consumer: &str) -> Result<(i64, Option<i64>), sqlx::Error> {
        DurableOutboxRepository::pending(&self.pool, consumer).await
    }

    pub async fn backlog(&self) -> Result<Vec<OutboxBacklog>, sqlx::Error> {
        DurableOutboxRepository::backlog(&self.pool).await
    }

    pub async fn replay_window(
        &self,
        consumer: &str,
        window: &OutboxReplayWindow,
    ) -> Result<Vec<ReplayItem>, sqlx::Error> {
        let query = ReplayQuery {
            consumer,
            since: window.since,
            until: window.until,
            limit: window.limit,
            after: window.after.as_ref(),
        };
        Ok(DurableOutboxRepository::replay_window(&self.pool, query)
            .await?
            .into_iter()
            .map(ReplayItem::from)
            .collect())
    }

    pub async fn claim(&self, consumer: &str) -> Result<Option<Delivery>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let row = DurableOutboxRepository::claim_one(&mut tx, consumer).await?;
        if let Some(row) = row {
            Ok(Some(Delivery { tx, row }))
        } else {
            tx.rollback().await?;
            Ok(None)
        }
    }
}

#[must_use]
#[derive(Debug)]
pub struct Delivery {
    tx: Transaction<'static, Postgres>,
    row: FactRow,
}

impl Delivery {
    pub fn id(&self) -> EventOutboxId {
        self.row.id.clone()
    }

    pub fn fact<T: DeserializeOwned>(&self) -> Result<ReportingFact<T>, serde_json::Error> {
        serde_json::from_value(self.row.fact.clone())
    }

    pub fn connection(&mut self) -> &mut PgConnection {
        &mut self.tx
    }

    pub async fn acknowledge(mut self) -> Result<(), sqlx::Error> {
        DurableOutboxRepository::mark_processed(&mut self.tx, &self.row.id).await?;
        self.tx.commit().await
    }

    pub async fn rollback(self) -> Result<(), sqlx::Error> {
        self.tx.rollback().await
    }
}
