use systemprompt_harness::command::role_rules;
use systemprompt_harness::members::drive::PERMISSION;
use systemprompt_models::session::rules::{Action, Rule};
use systemprompt_models::sessions::DriveWrite;

#[test]
fn the_remote_role_asks_before_each_of_the_six_drive_writes() {
    let rules = role_rules();
    assert_eq!(rules.len(), 6);
    for tool in DriveWrite::TOOLS {
        let pattern = format!("{tool} doc-1");
        let rule = rules.find(PERMISSION, &pattern);
        assert_eq!(rule.map(|rule| rule.action), Some(Action::Ask), "{tool}");
    }
}

#[test]
fn the_remote_role_rules_leave_drive_reads_to_the_configured_layers() {
    let rules = role_rules();
    for tool in ["drive_search", "drive_list", "drive_read"] {
        assert!(
            rules.find(PERMISSION, &format!("{tool} *")).is_none(),
            "{tool}"
        );
    }
}

#[test]
fn an_always_answer_recorded_after_the_role_rules_admits_that_write() {
    let mut rules = role_rules();
    rules.push(Rule::new(PERMISSION, "drive_trash *", Action::Allow));
    let trash = rules.find(PERMISSION, "drive_trash doc-1");
    let rename = rules.find(PERMISSION, "drive_rename doc-1");
    assert_eq!(trash.map(|rule| rule.action), Some(Action::Allow));
    assert_eq!(rename.map(|rule| rule.action), Some(Action::Ask));
}
