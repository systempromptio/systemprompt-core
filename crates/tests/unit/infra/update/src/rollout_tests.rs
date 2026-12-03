use systemprompt_update::{
    Admission, AdmissionReason, ReleaseRollout, RolloutBucket, RolloutCheck, RolloutProblem,
    UpdateError,
};

const FIRST: &str = "00000000-0000-4000-8000-000000000000";
const BELOW: &str = "00000000-0000-4000-8000-00007fffffff";
const MIDDLE: &str = "00000000-0000-4000-8000-000080000000";
const LAST: &str = "00000000-0000-4000-8000-0000ffffffff";

fn rollout(json: serde_json::Value) -> ReleaseRollout {
    serde_json::from_value(json).expect("a rollout")
}

fn decide(
    rollout: Option<&ReleaseRollout>,
    organization: Option<&str>,
    id: Option<&str>,
) -> Admission {
    systemprompt_update::rollout::decide(&RolloutCheck {
        offered: "0.9.0",
        running: "0.8.0",
        floor: None,
        rollout,
        organization,
        bucket: id.and_then(RolloutBucket::parse),
    })
    .expect("versions parse")
}

#[test]
fn without_a_rollout_every_install_is_admitted() {
    let admission = decide(None, None, Some(MIDDLE));
    assert!(admission.admitted);
    assert_eq!(admission.reason, AdmissionReason::NoRollout);
}

#[test]
fn a_rollout_of_another_version_holds_nothing_back() {
    let other =
        rollout(serde_json::json!({ "version": "0.8.0", "orgs": ["dynapps"], "percent": 0 }));
    let admission = decide(Some(&other), None, Some(LAST));
    assert!(admission.admitted);
    assert_eq!(
        admission.reason,
        AdmissionReason::OtherVersion {
            rollout: "0.8.0".to_owned()
        }
    );
}

#[test]
fn an_out_of_range_rollout_admits_everyone() {
    let wide = rollout(serde_json::json!({ "version": "0.9.0", "percent": 150 }));
    let admission = decide(Some(&wide), None, Some(LAST));
    assert!(admission.admitted);
    assert!(matches!(admission.reason, AdmissionReason::Invalid { .. }));
}

#[test]
fn an_organization_in_orgs_receives_the_version_and_another_does_not() {
    let orgs = rollout(serde_json::json!({ "version": "0.9.0", "orgs": ["dynapps", "indaws"] }));
    assert!(decide(Some(&orgs), Some("indaws"), Some(FIRST)).admitted);
    assert!(!decide(Some(&orgs), Some("acme"), Some(FIRST)).admitted);
    assert!(!decide(Some(&orgs), None, Some(FIRST)).admitted);
}

#[test]
fn an_organization_outside_orgs_still_enters_through_percent() {
    let both =
        rollout(serde_json::json!({ "version": "0.9.0", "orgs": ["dynapps"], "percent": 50 }));
    assert!(decide(Some(&both), Some("acme"), Some(BELOW)).admitted);
    assert!(!decide(Some(&both), Some("acme"), Some(MIDDLE)).admitted);
}

#[test]
fn the_bucket_is_the_install_ids_last_four_bytes() {
    for (id, raw) in [
        (FIRST, 0),
        (BELOW, 0x7fff_ffff),
        (MIDDLE, 0x8000_0000),
        (LAST, u32::MAX),
        ("6ba7b812-9dad-11d1-80b4-00c04fd430c8", 0x4fd4_30c8),
    ] {
        assert_eq!(
            RolloutBucket::parse(id).map(RolloutBucket::raw),
            Some(raw),
            "{id}"
        );
    }
    assert_eq!(
        RolloutBucket::parse(&format!("{LAST}\n")).map(RolloutBucket::place),
        Some(1.0)
    );
    assert_eq!(RolloutBucket::parse("not-a-uuid"), None);
}

#[test]
fn at_the_limit_an_install_is_in_only_strictly_below_the_percentage() {
    let at = |percent: u8, id: &str| {
        let plan = rollout(serde_json::json!({ "version": "0.9.0", "percent": percent }));
        decide(Some(&plan), None, Some(id)).admitted
    };
    assert!(at(50, BELOW));
    assert!(!at(50, MIDDLE));
    assert!(!at(0, FIRST));
    assert!(at(100, MIDDLE));
}

#[test]
fn an_install_without_an_id_is_outside_the_percentage() {
    let all = rollout(serde_json::json!({ "version": "0.9.0", "percent": 100 }));
    assert!(!decide(Some(&all), None, None).admitted);
    let no_one = rollout(serde_json::json!({ "version": "0.9.0" }));
    let admission = decide(Some(&no_one), None, None);
    assert!(admission.admitted);
    assert_eq!(admission.reason, AdmissionReason::NamesNoOne);
}

#[test]
fn a_held_release_reaches_no_one() {
    let held = rollout(
        serde_json::json!({ "version": "0.9.0", "orgs": ["dynapps"], "percent": 100, "hold": true }),
    );
    let admission = decide(Some(&held), Some("dynapps"), Some(FIRST));
    assert!(!admission.admitted);
    assert_eq!(admission.reason, AdmissionReason::Held);
}

#[test]
fn the_floor_forces_a_release_that_reaches_it_whatever_the_rollout() {
    let held = rollout(serde_json::json!({ "version": "0.9.0", "hold": true }));
    let check = |floor: &'static str| {
        systemprompt_update::rollout::decide(&RolloutCheck {
            offered: "0.9.0",
            running: "0.8.0",
            floor: Some(floor),
            rollout: Some(&held),
            organization: None,
            bucket: None,
        })
        .expect("versions parse")
    };
    let forced = check("0.9.0");
    assert!(forced.admitted && forced.required);
    assert_eq!(
        forced.reason,
        AdmissionReason::Forced {
            floor: "0.9.0".to_owned()
        }
    );
    let above = check("1.0.0");
    assert!(!above.admitted && !above.required);
    let below = check("0.7.0");
    assert!(!below.admitted && !below.required);
}

#[test]
fn an_unparseable_floor_is_a_typed_error() {
    let result = systemprompt_update::rollout::decide(&RolloutCheck {
        offered: "0.9.0",
        running: "0.8.0",
        floor: Some("soon"),
        rollout: None,
        organization: None,
        bucket: None,
    });
    assert!(matches!(result, Err(UpdateError::BadFloorVersion { .. })));
}

#[test]
fn a_releases_rollout_must_be_a_rollout_of_that_release() {
    assert!(
        ReleaseRollout::parse(
            r#"{ "version": "0.9.0", "orgs": ["dynapps"], "percent": 10 }"#,
            "0.9.0"
        )
        .is_ok()
    );
    assert_eq!(
        ReleaseRollout::parse(r#"{ "version": "0.8.0" }"#, "0.9.0"),
        Err(RolloutProblem::OtherVersion {
            found: "0.8.0".to_owned(),
            expected: "0.9.0".to_owned()
        })
    );
    assert_eq!(
        ReleaseRollout::parse("{}", "0.9.0"),
        Err(RolloutProblem::NotARollout)
    );
    assert_eq!(
        ReleaseRollout::parse("{ not json", "0.9.0"),
        Err(RolloutProblem::NotARollout)
    );
    assert_eq!(
        ReleaseRollout::parse(r#"{ "version": "0.9.0", "percent": 150 }"#, "0.9.0"),
        Err(RolloutProblem::PercentOutOfRange(150))
    );
    assert!(
        RolloutProblem::NotARollout
            .to_string()
            .starts_with("not a rollout")
    );
}

#[test]
fn a_feed_without_a_rollout_still_parses_and_one_with_it_round_trips() {
    let old: systemprompt_update::ReleaseManifest = serde_json::from_value(serde_json::json!({
        "version": "0.9.0", "sha256": "ab".repeat(32), "size": 10,
    }))
    .expect("an old feed parses");
    assert_eq!(old.rollout, None);
    assert!(
        serde_json::to_value(&old)
            .expect("serialise")
            .get("rollout")
            .is_none()
    );
    let new: systemprompt_update::ReleaseManifest = serde_json::from_value(serde_json::json!({
        "version": "0.9.0", "sha256": "ab".repeat(32), "size": 10,
        "rollout": { "version": "0.9.0", "percent": 10, "hold": false, "future": 1 },
    }))
    .expect("a feed with a rollout parses");
    let plan = new.rollout.expect("rollout");
    assert_eq!(plan.percent, Some(10));
    assert!(!plan.hold);
}
