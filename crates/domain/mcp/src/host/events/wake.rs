//! The wake signal for one server's event streams: a `LISTEN` on the publish
//! channel that bumps a counter each time that server publishes.
//!
//! A lost or unavailable listener is retried with exponential backoff, and
//! the counter is bumped on every reconnect so streams read what they missed.
//! Streams also read on every heartbeat, so a missed notification delays an
//! event by at most one heartbeat.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgListener;
use systemprompt_identifiers::McpServerId;
use systemprompt_traits::BackgroundTasks;
use tokio::sync::watch;

use crate::repository::MCP_EVENTS_CHANNEL;

const BACKOFF_START: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);

pub(super) fn spawn(
    pool: Arc<PgPool>,
    server: McpServerId,
    tasks: &BackgroundTasks,
) -> watch::Receiver<u64> {
    let (sender, receiver) = watch::channel::<u64>(0);
    tasks.spawn_cancellable("mcp_events_wake", move |shutdown| {
        run(pool, server, sender, shutdown.cancelled_owned())
    });
    receiver
}

async fn run(
    pool: Arc<PgPool>,
    server: McpServerId,
    sender: watch::Sender<u64>,
    shutdown: impl Future<Output = ()> + Send,
) {
    tokio::pin!(shutdown);
    let mut backoff = BACKOFF_START;
    loop {
        match listen(&pool).await {
            Ok(mut listener) => {
                backoff = BACKOFF_START;
                bump(&sender);
                loop {
                    let received = tokio::select! {
                        () = &mut shutdown => return,
                        received = listener.recv() => received,
                    };
                    match received {
                        Ok(notification) if notification.payload() == server.as_str() => {
                            bump(&sender);
                        },
                        Ok(_) => {},
                        Err(error) => {
                            tracing::warn!(server = %server, error = %error, "MCP events listener lost; reconnecting");
                            break;
                        },
                    }
                }
            },
            Err(error) => {
                tracing::warn!(server = %server, error = %error, retry_in_secs = backoff.as_secs(), "MCP events listener unavailable; streams read on heartbeat");
            },
        }
        tokio::select! {
            () = &mut shutdown => return,
            () = tokio::time::sleep(backoff) => {},
        }
        backoff = (backoff * 2).min(BACKOFF_MAX);
    }
}

fn bump(sender: &watch::Sender<u64>) {
    sender.send_modify(|count| *count = count.wrapping_add(1));
}

async fn listen(pool: &PgPool) -> Result<PgListener, sqlx::Error> {
    let mut listener = PgListener::connect_with(pool).await?;
    listener.listen(MCP_EVENTS_CHANNEL).await?;
    Ok(listener)
}
