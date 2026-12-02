//! A sync pass driven over an exchange: the feed read, the outbox sent, an
//! offline Governance kept for later.

use std::sync::Mutex;

use async_trait::async_trait;
use systemprompt_routines::store::{
    LocalEdit, PutRoutineBody, PutRunBody, SyncAnswer, SyncCall, SyncExchange, SyncPass,
    SyncRequest, sync_pass,
};

use crate::fake_governance::FakeGovernance;
use crate::fixtures::TestResult;
use crate::sync::{Device, id, routine};

struct Exchange {
    gov: Mutex<FakeGovernance>,
    refuse_cursor: Mutex<bool>,
    calls: Mutex<Vec<String>>,
}

impl Exchange {
    fn new(gov: FakeGovernance) -> Self {
        Self {
            gov: Mutex::new(gov),
            refuse_cursor: Mutex::new(false),
            calls: Mutex::new(Vec::new()),
        }
    }
}

fn revision(tag: Option<&String>) -> Option<i64> {
    tag.and_then(|tag| tag.trim_matches('"').parse().ok())
}

fn request_of(call: &SyncCall) -> Option<SyncRequest> {
    let (kind, key) = call.path.rsplit_once('/')?;
    let body = call.body.as_deref().unwrap_or_default();
    match (call.method, kind.ends_with("/runs")) {
        ("PUT", true) => Some(SyncRequest::PutRun {
            run: systemprompt_routines::model::RunId::try_new(key).ok()?,
            body: serde_json::from_slice::<PutRunBody>(body).ok()?,
        }),
        ("PUT", false) => Some(SyncRequest::PutRoutine {
            routine: id(key).ok()?,
            if_match: revision(call.if_match.as_ref()),
            body: Box::new(serde_json::from_slice::<PutRoutineBody>(body).ok()?),
        }),
        ("DELETE", _) => Some(SyncRequest::DeleteRoutine {
            routine: id(key).ok()?,
            if_match: revision(call.if_match.as_ref())?,
        }),
        _ => None,
    }
}

#[async_trait]
impl SyncExchange for Exchange {
    async fn exchange(&self, call: SyncCall) -> Option<SyncAnswer> {
        self.calls
            .lock()
            .ok()?
            .push(format!("{} {}", call.method, call.path));
        let mut gov = self.gov.lock().ok()?;
        if gov.down {
            return None;
        }
        if call.method == "GET" {
            let since = call
                .query
                .iter()
                .find(|(name, _)| *name == "since")
                .map(|(_, value)| value.clone());
            let mut refuse = self.refuse_cursor.lock().ok()?;
            if since.is_some() && *refuse {
                *refuse = false;
                return Some(SyncAnswer {
                    status: 400,
                    body: Vec::new(),
                });
            }
            let page = gov.changes(since.as_deref());
            return Some(SyncAnswer {
                status: 200,
                body: serde_json::to_vec(&page).ok()?,
            });
        }
        gov.handle(&request_of(&call)?)
    }
}

async fn pass(
    device: &mut Device,
    exchange: &Exchange,
) -> Result<systemprompt_routines::store::SyncReport, serde_json::Error> {
    let mut pass = SyncPass {
        state: &mut device.state,
        account: device.account.clone(),
        device: device.me.clone(),
        now: 2_000,
    };
    sync_pass(&mut pass, exchange).await
}

#[tokio::test]
async fn two_devices_meet_through_the_exchange() -> TestResult {
    let exchange = Exchange::new(FakeGovernance::default());
    let mut mac = Device::new('a', "Mac")?;
    let mut pc = Device::new('b', "PC")?;
    mac.edit(LocalEdit::Create {
        id: id("r")?,
        definition: routine("Digest")?,
    })?;
    let sent = pass(&mut mac, &exchange).await?;
    assert!(!sent.offline);
    assert_eq!(sent.sent, 1);
    assert!(mac.state.outbox().is_empty());
    let read = pass(&mut pc, &exchange).await?;
    assert_eq!(read.touched, vec![id("r")?]);
    assert_eq!(pc.names(), vec!["Digest".to_owned()]);
    let calls = exchange
        .calls
        .lock()
        .map(|calls| calls.clone())
        .unwrap_or_default();
    assert!(
        calls
            .iter()
            .any(|call| call.starts_with("PUT ") && call.ends_with("/routines/r"))
    );
    Ok(())
}

#[tokio::test]
async fn an_offline_governance_keeps_the_outbox() -> TestResult {
    let mut gov = FakeGovernance::default();
    gov.down = true;
    let exchange = Exchange::new(gov);
    let mut mac = Device::new('a', "Mac")?;
    mac.edit(LocalEdit::Create {
        id: id("r")?,
        definition: routine("Digest")?,
    })?;
    let report = pass(&mut mac, &exchange).await?;
    assert!(report.offline);
    assert_eq!(mac.state.outbox().len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_refused_cursor_reads_the_feed_again_from_the_start() -> TestResult {
    let exchange = Exchange::new(FakeGovernance::default());
    let mut mac = Device::new('a', "Mac")?;
    let mut pc = Device::new('b', "PC")?;
    pass(&mut pc, &exchange).await?;
    mac.edit(LocalEdit::Create {
        id: id("r")?,
        definition: routine("Digest")?,
    })?;
    pass(&mut mac, &exchange).await?;
    if let Ok(mut refuse) = exchange.refuse_cursor.lock() {
        *refuse = true;
    }
    let read = pass(&mut pc, &exchange).await?;
    assert_eq!(read.touched, vec![id("r")?]);
    Ok(())
}
