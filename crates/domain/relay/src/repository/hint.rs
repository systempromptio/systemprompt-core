//! The change hint over Postgres: `NOTIFY` on publish, a listener that
//! reconnects and hands each payload to the hub.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgListener;
use systemprompt_identifiers::UserId;
use tokio_util::sync::CancellationToken;

use crate::hint::{DesktopHint, HINT_CHANNEL, deliver};
use crate::hub::RelayHub;
use crate::ids::PeerId;

const RETRY: Duration = Duration::from_secs(5);

pub async fn publish_hint(
    pool: &PgPool,
    user: &UserId,
    except: Option<PeerId>,
    kind: &str,
) -> Result<(), sqlx::Error> {
    let payload = serde_json::to_string(&DesktopHint {
        user: user.clone(),
        except,
        kind: kind.to_owned(),
    })
    .map_err(|error| sqlx::Error::Encode(Box::new(error)))?;
    sqlx::query_scalar!(
        r#"SELECT 1 AS "sent!" FROM pg_notify($1, $2)"#,
        HINT_CHANNEL,
        payload
    )
    .fetch_one(pool)
    .await?;
    Ok(())
}

pub async fn listen_hints(hub: Arc<RelayHub>, pool: Arc<PgPool>, token: CancellationToken) {
    loop {
        let Some(listener) = subscribe(&pool, &token).await else {
            return;
        };
        if !forward_until_lost(&hub, listener, &token).await || !pause(&token).await {
            return;
        }
    }
}

async fn forward_until_lost(
    hub: &RelayHub,
    mut listener: PgListener,
    token: &CancellationToken,
) -> bool {
    loop {
        tokio::select! {
            () = token.cancelled() => return false,
            received = listener.recv() => match received {
                Ok(notification) => {
                    deliver(hub, notification.payload());
                },
                Err(sqlx::Error::PoolClosed) => return false,
                Err(error) => {
                    tracing::warn!(%error, "relay desktop hint listener lost its connection");
                    return true;
                },
            },
        }
    }
}

async fn subscribe(pool: &PgPool, token: &CancellationToken) -> Option<PgListener> {
    loop {
        match connect(pool).await {
            Ok(listener) => return Some(listener),
            Err(sqlx::Error::PoolClosed) => return None,
            Err(error) => {
                tracing::warn!(%error, "relay desktop hint listener could not subscribe");
                if !pause(token).await {
                    return None;
                }
            },
        }
    }
}

async fn connect(pool: &PgPool) -> Result<PgListener, sqlx::Error> {
    let mut listener = PgListener::connect_with(pool).await?;
    listener.listen(HINT_CHANNEL).await?;
    Ok(listener)
}

async fn pause(token: &CancellationToken) -> bool {
    tokio::select! {
        () = token.cancelled() => false,
        () = tokio::time::sleep(RETRY) => true,
    }
}
