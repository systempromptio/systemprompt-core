//! [`SubscriptionRepository`]: the runtime subscriptions in
//! `brain_subscriptions`, one row per subscriber and topic, and the
//! per-principal and per-agent injection counts the audiences view reports.
//!
//! A write is an upsert or, for `default`, a delete; neither touches a
//! fact, so no revision is recorded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{TopicId, UserId};
use systemprompt_models::brain::{Subscriber, SubscriberKind, Subscription, SubscriptionState};
use systemprompt_traits::RepositoryError;

use super::Pools;

#[derive(Debug, Clone)]
pub struct SubscriptionRepository {
    pools: Pools,
}

struct Row {
    subject_kind: String,
    subject_id: String,
    topic_id: String,
    state: String,
    set_by: String,
    set_at: DateTime<Utc>,
}

impl Row {
    fn into_subscription(self) -> Result<Subscription, RepositoryError> {
        let kind: SubscriberKind = self
            .subject_kind
            .parse()
            .map_err(|e| RepositoryError::decode("brain_subscriptions", e))?;
        let state: SubscriptionState = self
            .state
            .parse()
            .map_err(|e| RepositoryError::decode("brain_subscriptions", e))?;
        let topic = TopicId::try_new(self.topic_id)
            .map_err(|e| RepositoryError::decode("brain_subscriptions", e))?;
        Ok(Subscription {
            subscriber: Subscriber::new(kind, self.subject_id),
            topic,
            state,
            set_by: UserId::new(self.set_by),
            set_at: self.set_at,
        })
    }
}

fn split(subscribers: &[Subscriber]) -> (Vec<String>, Vec<String>) {
    subscribers
        .iter()
        .map(|s| (s.kind.as_str().to_owned(), s.id.clone()))
        .unzip()
}

impl SubscriptionRepository {
    pub(crate) const fn new(pools: Pools) -> Self {
        Self { pools }
    }

    pub async fn list_for(
        &self,
        subscribers: &[Subscriber],
    ) -> Result<Vec<Subscription>, RepositoryError> {
        if subscribers.is_empty() {
            return Ok(Vec::new());
        }
        let (kinds, ids) = split(subscribers);
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT s.subject_kind, s.subject_id, s.topic_id, s.state, s.set_by, s.set_at
               FROM brain_subscriptions s
               JOIN unnest($1::text[], $2::text[]) AS wanted(kind, id)
                 ON wanted.kind = s.subject_kind AND wanted.id = s.subject_id
               ORDER BY s.subject_kind, s.subject_id, s.topic_id"#,
            &kinds,
            &ids,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        rows.into_iter().map(Row::into_subscription).collect()
    }

    pub async fn list_all(&self) -> Result<Vec<Subscription>, RepositoryError> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT subject_kind, subject_id, topic_id, state, set_by, set_at
               FROM brain_subscriptions
               ORDER BY subject_kind, subject_id, topic_id"#
        )
        .fetch_all(&*self.pools.read)
        .await?;
        rows.into_iter().map(Row::into_subscription).collect()
    }

    pub async fn list_for_topic(
        &self,
        topic: &TopicId,
    ) -> Result<Vec<Subscription>, RepositoryError> {
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT subject_kind, subject_id, topic_id, state, set_by, set_at
               FROM brain_subscriptions
               WHERE topic_id = $1
               ORDER BY subject_kind, subject_id"#,
            topic.as_str(),
        )
        .fetch_all(&*self.pools.read)
        .await?;
        rows.into_iter().map(Row::into_subscription).collect()
    }

    pub async fn set(
        &self,
        subscriber: &Subscriber,
        topic: &TopicId,
        state: SubscriptionState,
        set_by: &UserId,
    ) -> Result<(), RepositoryError> {
        sqlx::query!(
            "INSERT INTO brain_subscriptions (subject_kind, subject_id, topic_id, state, set_by)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (subject_kind, subject_id, topic_id) DO UPDATE
             SET state = EXCLUDED.state, set_by = EXCLUDED.set_by, set_at = now()",
            subscriber.kind.as_str(),
            subscriber.id,
            topic.as_str(),
            state.as_str(),
            set_by.as_str(),
        )
        .execute(&*self.pools.write)
        .await?;
        Ok(())
    }

    pub async fn clear(
        &self,
        subscriber: &Subscriber,
        topic: &TopicId,
    ) -> Result<bool, RepositoryError> {
        let result = sqlx::query!(
            "DELETE FROM brain_subscriptions
             WHERE subject_kind = $1 AND subject_id = $2 AND topic_id = $3",
            subscriber.kind.as_str(),
            subscriber.id,
            topic.as_str(),
        )
        .execute(&*self.pools.write)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn list_given_since(
        &self,
        since: DateTime<Utc>,
    ) -> Result<Vec<(UserId, u64)>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT principal_user_id AS "principal!: UserId",
                      COALESCE(sum(jsonb_array_length(injected)), 0)::BIGINT AS "given!"
               FROM brain_recalls
               WHERE created_at >= $1 AND skipped IS NULL AND tokens > 0
               GROUP BY principal_user_id
               ORDER BY principal_user_id"#,
            since,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.principal, u64::try_from(row.given).unwrap_or(0)))
            .collect())
    }

    pub async fn list_agent_given_since(
        &self,
        since: DateTime<Utc>,
    ) -> Result<Vec<(String, u64)>, RepositoryError> {
        let rows = sqlx::query!(
            r#"SELECT agent AS "agent!",
                      COALESCE(sum(jsonb_array_length(injected)), 0)::BIGINT AS "given!"
               FROM brain_recalls
               WHERE created_at >= $1 AND skipped IS NULL AND tokens > 0
                 AND agent IS NOT NULL
               GROUP BY agent
               ORDER BY agent"#,
            since,
        )
        .fetch_all(&*self.pools.read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.agent, u64::try_from(row.given).unwrap_or(0)))
            .collect())
    }
}
