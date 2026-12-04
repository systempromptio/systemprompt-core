//! Which failed syncs mean the instance will not work, so a client puts its
//! sign-in gate over the window, and which leave the window as it is.

use systemprompt_models::session::time::Ago;
use systemprompt_screens::governance::{SyncFailure, SyncLine, unusable};

const fn failed(kind: SyncFailure) -> SyncLine {
    SyncLine::Failed {
        kind,
        ago: Ago::JustNow,
    }
}

#[test]
fn an_instance_out_of_reach_refusing_or_serving_no_harness_will_not_work() {
    for kind in [
        SyncFailure::Unreachable,
        SyncFailure::Refused,
        SyncFailure::BadSignature,
        SyncFailure::Insecure,
        SyncFailure::HarnessHostWithheld,
        SyncFailure::HarnessNotEnabledForUser,
    ] {
        assert!(unusable(kind), "{kind:?}");
        assert!(failed(kind).unusable(), "{kind:?}");
    }
}

#[test]
fn an_instance_that_still_answers_keeps_the_window() {
    for kind in [
        SyncFailure::RateLimited,
        SyncFailure::KeyChanged,
        SyncFailure::Stale,
        SyncFailure::Invalid,
        SyncFailure::Service,
    ] {
        assert!(!unusable(kind), "{kind:?}");
        assert!(!failed(kind).unusable(), "{kind:?}");
    }
}

#[test]
fn a_sync_that_has_not_failed_keeps_the_window() {
    for line in [
        SyncLine::SignedOut,
        SyncLine::Inactive,
        SyncLine::NoSync,
        SyncLine::Waiting,
        SyncLine::Syncing,
        SyncLine::Synced { ago: Ago::JustNow },
    ] {
        assert!(!line.unusable(), "{line:?}");
    }
}
