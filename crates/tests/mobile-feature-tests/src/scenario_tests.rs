//! The scenario set as data, run through the phone composition on the host:
//! every scenario passes, or is reported as not runnable with the surface it
//! lacks, or as not composed in this build. Nothing is skipped in silence.

use std::collections::BTreeSet;

use crate::scenario::{Slice, Verdict, dir, load_all, run};

const NUMBERED: u32 = 28;

#[tokio::test]
async fn every_scenario_passes_or_names_what_it_lacks() {
    let scenarios = load_all().unwrap();
    let mut report = Vec::new();
    let mut failures = Vec::new();
    for (name, scenario) in &scenarios {
        let line = format!(
            "{name} (#{} {}, {})",
            scenario.number, scenario.title, scenario.screen
        );
        match run(scenario).await {
            Verdict::Passed => report.push(format!("passed        {line}")),
            Verdict::NotRunnable { missing } => {
                report.push(format!("not runnable  {line}: missing {missing}"));
            },
            Verdict::NotComposed { feature } => {
                report.push(format!(
                    "not composed  {line}: {feature:?} is not in this build"
                ));
            },
            Verdict::Failed { reason } => failures.push(format!("{line}: {reason}")),
        }
        for clause in &scenario.unasserted {
            report.push(format!("not asserted  {name}: {clause}"));
        }
    }
    eprintln!(
        "mobile scenarios ({}):\n{}",
        dir().display(),
        report.join("\n")
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_set_holds_each_numbered_scenario_once_and_the_composition_scenario() {
    let scenarios = load_all().unwrap();
    let numbered: BTreeSet<u32> = scenarios
        .iter()
        .filter(|(_, scenario)| scenario.slice != Slice::Composition)
        .map(|(_, scenario)| scenario.number)
        .collect();
    let composition = scenarios
        .iter()
        .filter(|(_, scenario)| scenario.slice == Slice::Composition)
        .count();

    assert_eq!(numbered, (1..=NUMBERED).collect::<BTreeSet<_>>());
    assert_eq!(scenarios.len(), NUMBERED as usize + 1);
    assert_eq!(composition, 1);
    for (name, scenario) in &scenarios {
        assert!(
            name.starts_with(&format!("{:02}-", scenario.number)),
            "{name} is numbered {}",
            scenario.number
        );
    }
}

#[test]
fn a_scenario_that_cannot_run_names_the_surface_and_fakes_no_steps() {
    for (name, scenario) in load_all().unwrap() {
        if let Some(missing) = &scenario.missing {
            assert!(
                !missing.trim().is_empty(),
                "{name} names no missing surface"
            );
            assert!(scenario.steps.is_empty(), "{name} cannot run but has steps");
            assert!(
                !scenario.expect.is_empty(),
                "{name} states no expected fact"
            );
        } else {
            assert!(!scenario.steps.is_empty(), "{name} takes no step");
            assert!(!scenario.expect.is_empty(), "{name} checks no fact");
        }
    }
}
