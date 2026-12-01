//! A local session's log is uploaded to the instance in order, resumes after
//! a disconnect with no gap and no duplicate, shows the instance unreachable
//! as offline, and is trimmed from the journal once acknowledged.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use parking_lot::Mutex;
use systemprompt_engine::run::publish::{
    Ingest, IngestError, Journal, PUBLISH_BATCH, PublishRefusal, PublishState, Publisher,
};
use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::AgUiEventBuilder;
use systemprompt_models::sessions::{PublishAck, PublishBatch, SessionCursor, TurnIndex};

#[derive(Default)]
struct Instance {
    log: Mutex<Vec<u64>>,
    offline: AtomicBool,
    lose_answer: AtomicBool,
    calls: AtomicUsize,
}

impl Instance {
    fn acknowledged(&self) -> Option<SessionCursor> {
        self.log.lock().last().copied().map(SessionCursor)
    }

    fn seqs(&self) -> Vec<u64> {
        self.log.lock().clone()
    }
}

#[async_trait::async_trait]
impl Ingest for Instance {
    async fn publish(
        &self,
        _context_id: &ContextId,
        batch: &PublishBatch,
    ) -> Result<PublishAck, IngestError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.offline.load(Ordering::SeqCst) {
            return Err(IngestError::Unreachable {
                source: "connection refused".into(),
            });
        }
        {
            let mut log = self.log.lock();
            let held = log.last().copied();
            for event in &batch.events {
                if held.is_some_and(|held| event.seq.0 <= held) {
                    continue;
                }
                let expected = log.last().map_or(0, |last| last + 1);
                if event.seq.0 != expected {
                    return Err(IngestError::Refused(PublishRefusal::Gap {
                        acknowledged: log.last().copied().map(SessionCursor),
                    }));
                }
                log.push(event.seq.0);
            }
        }
        if self.lose_answer.swap(false, Ordering::SeqCst) {
            return Err(IngestError::Unreachable {
                source: "connection reset before the answer".into(),
            });
        }
        Ok(PublishAck {
            acknowledged: self.acknowledged(),
        })
    }
}

async fn publisher(dir: &std::path::Path, instance: &Arc<Instance>) -> Publisher {
    let journal = Journal::open(dir, ContextId::generate()).await.unwrap();
    Publisher::new(journal, Arc::clone(instance) as Arc<dyn Ingest>)
}

async fn record(publisher: &Publisher, count: usize) {
    for step in 0..count {
        publisher
            .record(TurnIndex(0), AgUiEventBuilder::step_started(format!("step {step}")))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn events_are_uploaded_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let instance = Arc::new(Instance::default());
    let publisher = publisher(dir.path(), &instance).await;
    record(&publisher, PUBLISH_BATCH + 5).await;

    let state = publisher.flush().await.unwrap();

    assert_eq!(state, PublishState::Synced);
    let expected: Vec<u64> = (0..u64::try_from(PUBLISH_BATCH + 5).unwrap()).collect();
    assert_eq!(instance.seqs(), expected);
    assert_eq!(instance.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_disconnect_resumes_with_no_gap_and_no_duplicate() {
    let dir = tempfile::tempdir().unwrap();
    let instance = Arc::new(Instance::default());
    let publisher = publisher(dir.path(), &instance).await;
    record(&publisher, 3).await;
    publisher.flush().await.unwrap();

    instance.offline.store(true, Ordering::SeqCst);
    record(&publisher, 3).await;
    assert!(publisher.flush().await.unwrap().is_offline());

    instance.offline.store(false, Ordering::SeqCst);
    instance.lose_answer.store(true, Ordering::SeqCst);
    record(&publisher, 2).await;
    assert!(publisher.flush().await.unwrap().is_offline());
    assert_eq!(instance.seqs(), (0..8).collect::<Vec<_>>());

    assert_eq!(publisher.flush().await.unwrap(), PublishState::Synced);
    assert_eq!(instance.seqs(), (0..8).collect::<Vec<_>>());
}

#[tokio::test]
async fn an_unreachable_instance_is_shown_offline() {
    let dir = tempfile::tempdir().unwrap();
    let instance = Arc::new(Instance::default());
    instance.offline.store(true, Ordering::SeqCst);
    let publisher = publisher(dir.path(), &instance).await;
    let state = publisher.state();
    record(&publisher, 2).await;
    assert_eq!(
        *state.borrow(),
        PublishState::Pending { unacknowledged: 2 }
    );

    publisher.flush().await.unwrap();
    assert_eq!(
        *state.borrow(),
        PublishState::Offline { unacknowledged: 2 }
    );

    record(&publisher, 1).await;
    assert_eq!(
        *state.borrow(),
        PublishState::Offline { unacknowledged: 3 }
    );

    instance.offline.store(false, Ordering::SeqCst);
    publisher.flush().await.unwrap();
    assert_eq!(*state.borrow(), PublishState::Synced);
}

#[tokio::test]
async fn the_journal_is_trimmed_once_acknowledged_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let context_id = ContextId::generate();
    let instance = Arc::new(Instance::default());
    instance.offline.store(true, Ordering::SeqCst);
    let journal = Journal::open(dir.path(), context_id.clone()).await.unwrap();
    let publisher = Publisher::new(journal, Arc::clone(&instance) as Arc<dyn Ingest>);
    record(&publisher, 4).await;
    publisher.flush().await.unwrap();
    drop(publisher);

    let reopened = Journal::open(dir.path(), context_id.clone()).await.unwrap();
    assert_eq!(reopened.pending().len(), 4);
    assert_eq!(reopened.acknowledged(), None);

    instance.offline.store(false, Ordering::SeqCst);
    let publisher = Publisher::new(reopened, Arc::clone(&instance) as Arc<dyn Ingest>);
    assert_eq!(publisher.flush().await.unwrap(), PublishState::Synced);
    drop(publisher);

    let trimmed = Journal::open(dir.path(), context_id).await.unwrap();
    assert!(trimmed.pending().is_empty());
    assert_eq!(trimmed.acknowledged(), Some(SessionCursor(3)));
    assert_eq!(trimmed.next_cursor(), SessionCursor(4));
}

#[tokio::test]
async fn a_line_cut_short_by_a_crash_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let context_id = ContextId::generate();
    let mut journal = Journal::open(dir.path(), context_id.clone()).await.unwrap();
    journal
        .append(TurnIndex(0), AgUiEventBuilder::step_started("kept"))
        .await
        .unwrap();
    let path = dir.path().join(format!("{}.jsonl", context_id.as_str()));
    let mut raw = std::fs::read(&path).unwrap();
    raw.extend_from_slice(br#"{"seq":1,"turn":0,"ev"#);
    std::fs::write(&path, raw).unwrap();

    let reopened = Journal::open(dir.path(), context_id).await.unwrap();
    assert_eq!(reopened.pending().len(), 1);
    assert_eq!(reopened.next_cursor(), SessionCursor(1));
}

#[tokio::test]
async fn an_answer_that_acknowledges_nothing_is_a_stall() {
    struct Deaf;

    #[async_trait::async_trait]
    impl Ingest for Deaf {
        async fn publish(
            &self,
            _context_id: &ContextId,
            _batch: &PublishBatch,
        ) -> Result<PublishAck, IngestError> {
            Ok(PublishAck { acknowledged: None })
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let journal = Journal::open(dir.path(), ContextId::generate()).await.unwrap();
    let publisher = Publisher::new(journal, Arc::new(Deaf));
    record(&publisher, 1).await;
    assert_eq!(
        publisher.flush().await.unwrap(),
        PublishState::Refused {
            unacknowledged: 1,
            reason: PublishRefusal::Stalled,
        }
    );
}
