use systemprompt_engine::store::{IdClock, SessionId};
use systemprompt_traits::CancellationToken;

use crate::members::remote::support::engine;

#[tokio::test]
async fn a_session_the_store_does_not_hold_is_not_found_to_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let engine = engine(dir.path(), &cancel);
    let unknown = SessionId::mint(&IdClock::new());

    assert!(engine.get(&unknown).await.unwrap().is_none());
}
