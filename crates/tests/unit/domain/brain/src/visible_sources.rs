//! The sources counts a non-admin reads: only the visible facts handed in
//! are counted, a fact before the window still counts as waiting, and the
//! source kind and week come from the fact's own source and creation time.

use systemprompt_brain::service::count_visible_sources;
use systemprompt_models::brain::{FactSource, FactStatus};

use crate::fixtures::{at, user};
use crate::recall_fixtures::{brain_fact, with_source};

#[test]
fn only_the_facts_handed_in_are_counted() {
    let since = at(1_700_000_000);
    let week = at(1_700_600_000);
    let mut this_week = brain_fact(1, "decision");
    this_week.created_at = at(1_700_700_000);
    let mut entered = with_source(
        brain_fact(2, "decision"),
        FactSource::EnteredBy {
            user_id: user("ana"),
        },
    );
    entered.status = FactStatus::Proposed;
    entered.created_at = at(1_700_100_000);
    let mut old = brain_fact(3, "decision");
    old.status = FactStatus::Proposed;
    old.created_at = at(1_600_000_000);
    let counts = count_visible_sources(&[this_week, entered, old], since, week);
    assert_eq!(counts.waiting, 2);
    let kinds: Vec<(&str, i64, i64, i64)> = counts
        .kinds
        .iter()
        .map(|row| {
            (
                row.source_kind.as_str(),
                row.added,
                row.added_week,
                row.confirmed,
            )
        })
        .collect();
    assert_eq!(kinds, vec![("document", 1, 1, 1), ("entered_by", 1, 0, 0)]);
    let added: i64 = counts
        .by_week
        .iter()
        .map(|w| w.entered + w.document + w.feed + w.agent)
        .sum();
    assert_eq!(added, 2);
}

#[test]
fn no_visible_facts_count_nothing() {
    let counts = count_visible_sources(&[], at(0), at(0));
    assert_eq!(counts.waiting, 0);
    assert!(counts.kinds.is_empty());
    assert!(counts.by_week.is_empty());
}
