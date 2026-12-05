//! The control consumer: each queued command is handed over once across a
//! reconnect and a restart, acknowledged only after it is applied, and the
//! consumer reads as offline while the instance cannot be reached. A refused
//! device credential is renewed once and the queue read again; one the
//! renewal cannot replace reads as refused and is not renewed in a loop.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use systemprompt_device::client::ClientError;
use systemprompt_device::control::{
    ControlConsumer, ControlCursor, ControlLink, ControlLinkError, ControlSource, Renewal,
};
use systemprompt_device::protocol::DeviceCredential;
use systemprompt_identifiers::{ContextId, DeviceId};
use systemprompt_models::sessions::{ControlBatch, ControlEnvelope, DeviceControl};
use systemprompt_traits::CancellationToken;

#[derive(Default)]
struct Queue {
    commands: Vec<ControlEnvelope>,
    offline_reads: usize,
    refused_reads: usize,
    renewal: Option<Renewal>,
    renewed: Vec<Option<String>>,
    reads: Vec<Option<u64>>,
    acknowledged: Vec<u64>,
}

#[derive(Default)]
struct FakeQueue(Mutex<Queue>);

#[async_trait::async_trait]
impl ControlSource for FakeQueue {
    async fn read(&self, after: Option<u64>) -> Result<ControlBatch, ControlLinkError> {
        let mut queue = self.0.lock().unwrap();
        queue.reads.push(after);
        if queue.offline_reads > 0 {
            queue.offline_reads -= 1;
            return Err(ControlLinkError::Unreachable(ClientError::InvalidInput {
                what: "offline",
            }));
        }
        if queue.refused_reads > 0 {
            queue.refused_reads -= 1;
            return Err(ControlLinkError::DeviceRefused(
                DeviceCredential::new("sp_device_old").unwrap(),
            ));
        }
        let commands = queue
            .commands
            .iter()
            .filter(|command| after.is_none_or(|after| command.seq > after))
            .cloned()
            .collect();
        Ok(ControlBatch { commands })
    }

    async fn acknowledge(&self, through: u64) -> Result<(), ControlLinkError> {
        self.0.lock().unwrap().acknowledged.push(through);
        Ok(())
    }

    async fn renew(&self, refused: Option<&DeviceCredential>) -> Renewal {
        let mut queue = self.0.lock().unwrap();
        queue
            .renewed
            .push(refused.map(|credential| credential.expose().to_owned()));
        queue.renewal.unwrap_or(Renewal::Refused)
    }
}

fn envelope(seq: u64) -> ControlEnvelope {
    ControlEnvelope {
        seq,
        context_id: ContextId::generate(),
        device_id: DeviceId::try_new("device-1").expect("device id"),
        command: DeviceControl::Cancel,
        sent_by: None,
        created_at: Utc::now(),
        expires_at: Utc::now(),
    }
}

fn queue(seqs: &[u64]) -> Arc<FakeQueue> {
    let fake = FakeQueue::default();
    fake.0.lock().unwrap().commands = seqs.iter().copied().map(envelope).collect();
    Arc::new(fake)
}

async fn consumer(source: &Arc<FakeQueue>, cursor: &ControlCursor) -> ControlConsumer {
    let source: Arc<dyn ControlSource> = Arc::<FakeQueue>::clone(source);
    ControlConsumer::open(source, cursor.clone())
        .await
        .unwrap()
        .polling_every(Duration::from_millis(5))
}

async fn next_seq(consumer: &mut ControlConsumer) -> u64 {
    let cancel = CancellationToken::new();
    tokio::time::timeout(Duration::from_secs(10), consumer.next(&cancel))
        .await
        .expect("a command arrives")
        .expect("the consumer is not cancelled")
        .seq
}

#[tokio::test]
async fn a_command_is_handed_over_once_across_a_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let cursor = ControlCursor::at(dir.path().join("control.cursor"));
    let source = queue(&[1]);
    let mut consumer = consumer(&source, &cursor).await;
    let link = consumer.link();

    assert_eq!(next_seq(&mut consumer).await, 1);
    source.0.lock().unwrap().offline_reads = 1;
    source.0.lock().unwrap().commands.push(envelope(2));

    assert_eq!(
        next_seq(&mut consumer).await,
        2,
        "1 is not handed over again"
    );
    assert_eq!(*link.borrow(), ControlLink::Online);
    let reads = source.0.lock().unwrap().reads.clone();
    assert!(
        reads.iter().filter(|after| **after == Some(1)).count() >= 2,
        "{reads:?}"
    );
    assert!(
        source.0.lock().unwrap().acknowledged.is_empty(),
        "nothing applied, nothing acknowledged"
    );
}

#[tokio::test]
async fn the_consumer_reads_as_offline_while_the_instance_is_unreachable() {
    let dir = tempfile::tempdir().unwrap();
    let cursor = ControlCursor::at(dir.path().join("control.cursor"));
    let source = queue(&[]);
    source.0.lock().unwrap().offline_reads = usize::MAX;
    let mut consumer = consumer(&source, &cursor).await;
    let link = consumer.link();
    let cancel = CancellationToken::new();
    let waited = tokio::time::timeout(Duration::from_millis(3500), consumer.next(&cancel)).await;
    assert!(waited.is_err(), "nothing is handed over while offline");
    assert_eq!(*link.borrow(), ControlLink::Offline);
    let reads = source.0.lock().unwrap().reads.len();
    assert!(
        reads <= 3,
        "the consumer backs off (1 s, then 2 s): {reads} reads in 3.5 s"
    );
}

#[tokio::test]
async fn an_applied_command_is_acknowledged_and_not_handed_over_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let cursor = ControlCursor::at(dir.path().join("control.cursor"));
    let source = queue(&[1, 2]);
    {
        let mut first = consumer(&source, &cursor).await;
        assert_eq!(next_seq(&mut first).await, 1);
        first.applied(1).await.unwrap();
        assert_eq!(next_seq(&mut first).await, 2);
    }
    assert_eq!(source.0.lock().unwrap().acknowledged, vec![1]);
    assert_eq!(cursor.load().await.unwrap(), Some(1));

    let mut restarted = consumer(&source, &cursor).await;
    assert_eq!(restarted.applied_through(), Some(1));
    assert_eq!(
        next_seq(&mut restarted).await,
        2,
        "the command handed over but not applied comes again; the applied one does not"
    );
}

#[tokio::test]
async fn a_refused_device_credential_is_renewed_once_and_the_queue_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let cursor = ControlCursor::at(dir.path().join("control.cursor"));
    let source = queue(&[1]);
    {
        let mut held = source.0.lock().unwrap();
        held.refused_reads = 1;
        held.renewal = Some(Renewal::Renewed);
    }
    let mut consumer = consumer(&source, &cursor).await;
    let link = consumer.link();

    assert_eq!(next_seq(&mut consumer).await, 1);

    let held = source.0.lock().unwrap();
    assert_eq!(held.renewed, vec![Some("sp_device_old".to_owned())]);
    assert_eq!(held.reads.len(), 2, "{:?}", held.reads);
    drop(held);
    assert_eq!(*link.borrow(), ControlLink::Online);
}

#[tokio::test]
async fn a_credential_the_renewal_cannot_replace_reads_as_refused() {
    let dir = tempfile::tempdir().unwrap();
    let cursor = ControlCursor::at(dir.path().join("control.cursor"));
    let source = queue(&[1]);
    {
        let mut held = source.0.lock().unwrap();
        held.refused_reads = usize::MAX;
        held.renewal = Some(Renewal::Renewed);
    }
    let mut consumer = consumer(&source, &cursor).await;
    let link = consumer.link();
    let cancel = CancellationToken::new();

    let waited = tokio::time::timeout(Duration::from_millis(500), consumer.next(&cancel)).await;

    assert!(waited.is_err(), "nothing is handed over while refused");
    assert_eq!(*link.borrow(), ControlLink::Refused);
    assert_eq!(
        source.0.lock().unwrap().renewed.len(),
        1,
        "a renewed credential refused again is not renewed in a loop"
    );
}
