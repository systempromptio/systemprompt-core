use systemprompt_brain::recall::tiers::follow_up::hinted;

#[test]
fn every_hinted_subject_takes_the_declared_weight_in_order() {
    let matched = hinted(
        vec![
            ("client".to_owned(), "calloway".to_owned()),
            ("project".to_owned(), "calloway-replatform".to_owned()),
        ],
        0.5,
    );
    assert_eq!(matched.kinds, vec!["client", "project"]);
    assert_eq!(matched.ids, vec!["calloway", "calloway-replatform"]);
    assert_eq!(matched.scores, vec![0.5, 0.5]);
}

#[test]
fn a_hint_never_scores_above_an_exact_match_and_no_subject_hints_nothing() {
    let over = hinted(vec![("client".to_owned(), "calloway".to_owned())], 1.7);
    assert_eq!(over.scores, vec![1.0]);
    assert!(hinted(Vec::new(), 0.5).is_empty());
}
