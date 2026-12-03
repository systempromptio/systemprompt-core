use chrono::TimeDelta;
use systemprompt_device::client::ClientError;
use systemprompt_device::view::{AccountStatus, SignInFailure, SignInOutcome};
use systemprompt_harness::client::instances::{
    InstanceObservations, KeptWork, LapseReason, PersonSession, ReconnectFailure, WithheldWork,
    expiry_notice, lapse_notice, lapse_reason, reconnect_failure,
};

use super::support::{account, at, id, lapse, ledger_of, snapshot};

#[test]
fn an_ended_person_session_keeps_scheduled_runs_and_renews_the_key() {
    let accounts = snapshot(vec![account("a", "A", true, AccountStatus::SignedIn)]);
    let mut ledger = ledger_of(&accounts);
    assert!(lapse_notice(&accounts, &ledger, &id("a")).is_none());
    ledger.lapse(&id("a"), lapse(LapseReason::SessionEnded, true));
    let notice = lapse_notice(&accounts, &ledger, &id("a"));
    let Some(notice) = notice else {
        unreachable!("a lapse has a notice");
    };
    assert!(notice.kept.contains(&KeptWork::ScheduledRuns));
    assert_eq!(notice.withheld, [WithheldWork::Chats, WithheldWork::Drive]);
    assert!(notice.resume.renews_key);
    assert!(!notice.waiting);
}

#[test]
fn a_refused_credential_withholds_everything_that_reaches_the_instance() {
    let mut accounts = snapshot(vec![account("a", "A", false, AccountStatus::SignedOut)]);
    accounts.signing_in = Some("https://a.example.com".to_owned());
    let mut ledger = ledger_of(&accounts);
    ledger.lapse(&id("a"), lapse(LapseReason::Revoked, true));
    let notice = lapse_notice(&accounts, &ledger, &id("a"));
    assert!(
        notice
            .as_ref()
            .is_some_and(|notice| notice.withheld.contains(&WithheldWork::ScheduledRuns))
    );
    assert!(
        notice
            .as_ref()
            .is_some_and(|notice| !notice.resume.renews_key && notice.waiting)
    );
}

#[test]
fn the_expiry_notice_shows_once_per_session() {
    let accounts = snapshot(vec![account("a", "A", true, AccountStatus::SignedIn)]);
    let mut seen = InstanceObservations::default();
    let until = at(0) + TimeDelta::hours(2);
    seen.person
        .insert(id("a"), PersonSession::Renewing { until });
    let shown = expiry_notice(&accounts, &seen, None, at(0));
    assert_eq!(shown.map(|notice| notice.until), Some(until));
    assert!(expiry_notice(&accounts, &seen, Some(until), at(0)).is_none());
}

#[test]
fn reconnect_failures_and_lapse_reasons() {
    assert_eq!(reconnect_failure(SignInOutcome::Cancelled), None);
    assert_eq!(
        reconnect_failure(SignInOutcome::Denied),
        Some(ReconnectFailure::Denied)
    );
    assert_eq!(
        reconnect_failure(SignInOutcome::Failed(SignInFailure::Unreachable)),
        Some(ReconnectFailure::Unreachable)
    );
    assert_eq!(
        reconnect_failure(SignInOutcome::Failed(SignInFailure::Refused)),
        Some(ReconnectFailure::Failed)
    );
    let refused = ClientError::Unauthorized {
        endpoint: "mint",
        error_key: None,
    };
    assert_eq!(lapse_reason(&refused, false), Some(LapseReason::Revoked));
    assert_eq!(lapse_reason(&refused, true), Some(LapseReason::Refused));
}

#[test]
fn the_person_session_is_read_from_the_end_the_instance_sent() {
    let now = at(0);
    assert_eq!(
        PersonSession::observed(Some(at(3_600)), AccountStatus::SignedIn, now),
        PersonSession::On { until: at(3_600) }
    );
    assert_eq!(
        PersonSession::observed(Some(at(-1)), AccountStatus::SignedIn, now),
        PersonSession::Ended
    );
    assert_eq!(
        PersonSession::observed(None, AccountStatus::SignedIn, now),
        PersonSession::Unavailable
    );
    assert_eq!(
        PersonSession::observed(Some(at(3_600)), AccountStatus::SignedOut, now),
        PersonSession::Unavailable
    );
}

#[test]
fn observing_the_people_fills_the_expiry_notice_and_keeps_a_renewal() {
    let accounts = snapshot(vec![
        account("a", "A", true, AccountStatus::SignedIn),
        account("b", "B", false, AccountStatus::SignedIn),
    ]);
    let until = std::collections::HashMap::from([(id("a"), at(3_600))]);
    let mut seen = InstanceObservations::default();
    seen.observe_people(&accounts.accounts, &until, at(0));
    assert_eq!(
        seen.person(&id("a")),
        PersonSession::On { until: at(3_600) }
    );
    assert_eq!(seen.person(&id("b")), PersonSession::Unavailable);
    let notice = expiry_notice(&accounts, &seen, None, at(0));
    assert_eq!(notice.map(|notice| notice.until), Some(at(3_600)));
    seen.person
        .insert(id("a"), PersonSession::Renewing { until: at(3_600) });
    seen.observe_people(&accounts.accounts, &until, at(10));
    assert_eq!(
        seen.person(&id("a")),
        PersonSession::Renewing { until: at(3_600) }
    );
}
