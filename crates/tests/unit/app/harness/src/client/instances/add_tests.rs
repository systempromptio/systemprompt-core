use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_device::view::AccountStatus;
use systemprompt_harness::client::instances::{
    AddInstance, AddProblem, AddStatus, AddressProbe, AddressProber, InstanceUrl, ProbedFacts,
    VersionGap,
};
use tokio::sync::Notify;

use super::support::{account, id};

#[derive(Debug)]
struct Fake {
    answer: AddressProbe,
    gate: Option<Arc<Notify>>,
}

#[async_trait]
impl AddressProber for Fake {
    async fn probe(&self, _url: &InstanceUrl) -> AddressProbe {
        if let Some(gate) = &self.gate {
            gate.notified().await;
        }
        self.answer.clone()
    }
}

fn facts(typed: &str) -> Option<ProbedFacts> {
    InstanceUrl::parse(typed).ok().map(|url| ProbedFacts {
        host: url.host(),
        label: "Acme".to_owned(),
        sign_in_hint: None,
        url,
    })
}

fn machine(answer: AddressProbe) -> AddInstance {
    AddInstance::new(Arc::new(Fake { answer, gate: None }))
}

#[tokio::test]
async fn a_valid_address_probes_and_a_known_one_names_its_instance() {
    let Some(found) = facts("acme.example.com") else {
        unreachable!("the address parses");
    };
    let add = machine(AddressProbe::Instance(found.clone()));
    add.input("acme.example.com");
    assert_eq!(add.state().status, AddStatus::Typing);
    add.settle(&[]).await;
    assert_eq!(add.state().status, AddStatus::Valid(found));
    add.input("https://a.example.com/");
    add.settle(&[account("a", "A", true, AccountStatus::SignedIn)])
        .await;
    assert_eq!(add.state().status, AddStatus::Known { account: id("a") });
}

#[tokio::test]
async fn refusals_read_as_problems() {
    let (Ok(floor), Ok(running)) = ("2.0.0".parse(), "1.0.0".parse()) else {
        unreachable!("the versions parse");
    };
    let add = machine(AddressProbe::BelowFloor(Box::new(VersionGap {
        floor,
        running,
    })));
    add.input("ftp://x");
    add.settle(&[]).await;
    assert_eq!(add.state().status, AddStatus::Invalid(AddProblem::Format));
    add.input("x.example.com");
    add.settle(&[]).await;
    assert!(matches!(
        add.state().status,
        AddStatus::Invalid(AddProblem::VersionTooOld(_))
    ));
    let add = machine(AddressProbe::Unreachable);
    add.input("x.example.com");
    add.settle(&[]).await;
    assert_eq!(
        add.state().status,
        AddStatus::Invalid(AddProblem::Unreachable)
    );
    add.reset();
    assert_eq!(add.state().status, AddStatus::Empty);
}

#[tokio::test]
async fn an_answer_for_a_replaced_attempt_is_dropped() {
    let gate = Arc::new(Notify::new());
    let add = AddInstance::new(Arc::new(Fake {
        answer: AddressProbe::Unreachable,
        gate: Some(Arc::clone(&gate)),
    }));
    add.input("x.example.com");
    let settling = {
        let add = add.clone();
        tokio::spawn(async move { add.settle(&[]).await })
    };
    tokio::task::yield_now().await;
    while add.state().status != AddStatus::Checking {
        tokio::task::yield_now().await;
    }
    add.input("y.example.com");
    gate.notify_one();
    assert!(settling.await.is_ok());
    assert_eq!(add.state().status, AddStatus::Typing);
}
