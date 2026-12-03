use systemprompt_update::prompt::tonight;
use systemprompt_update::{
    Deferral, DeferralPolicy, PromptCommand, PromptEvent, PromptState, UpdateInstant, UpdatePrompt,
};

const NOW: UpdateInstant = UpdateInstant(1_000_000);

fn ready(prompt: &mut UpdatePrompt, version: &str, required: bool) -> Vec<PromptCommand> {
    prompt.handle(PromptEvent::Ready {
        version: version.to_owned(),
        required,
        now: NOW,
    })
}

fn defer(prompt: &mut UpdatePrompt, deferral: Deferral) -> Vec<PromptCommand> {
    prompt.handle(PromptEvent::Defer {
        deferral,
        now: NOW,
        utc_offset_secs: 0,
    })
}

#[test]
fn a_ready_update_shows_the_pill_and_announces_once_per_version() {
    let mut prompt = UpdatePrompt::default();
    let commands = ready(&mut prompt, "1.2.0", false);
    assert_eq!(
        commands,
        vec![
            PromptCommand::ShowPill {
                version: "1.2.0".to_owned(),
                required: false
            },
            PromptCommand::Announce {
                version: "1.2.0".to_owned()
            },
        ]
    );
    assert_eq!(
        ready(&mut prompt, "1.2.0", false),
        Vec::<PromptCommand>::new()
    );
    let mut restarted = UpdatePrompt::new(DeferralPolicy::default(), Some("1.2.0".to_owned()));
    assert_eq!(ready(&mut restarted, "1.2.0", false).len(), 1);
}

#[test]
fn later_reminds_after_the_policys_wait() {
    let mut prompt = UpdatePrompt::default();
    ready(&mut prompt, "1.2.0", false);
    let at = NOW.after(DeferralPolicy::default().later_secs);
    assert_eq!(
        defer(&mut prompt, Deferral::Later),
        vec![PromptCommand::ArmTimer { at }]
    );
    assert_eq!(
        prompt.handle(PromptEvent::Tick { now: NOW.after(1) }),
        Vec::<PromptCommand>::new()
    );
    assert_eq!(
        prompt.handle(PromptEvent::Tick { now: at }),
        vec![PromptCommand::Announce {
            version: "1.2.0".to_owned()
        }]
    );
    assert!(matches!(prompt.state, PromptState::Offered { .. }));
}

#[test]
fn tonight_restarts_at_the_policys_local_hour() {
    let mut prompt = UpdatePrompt::default();
    ready(&mut prompt, "1.2.0", false);
    let at = tonight(NOW, 0, DeferralPolicy::default().tonight_hour);
    assert_eq!(
        defer(&mut prompt, Deferral::Tonight),
        vec![PromptCommand::ArmTimer { at }]
    );
    assert_eq!(
        prompt.handle(PromptEvent::Tick { now: at }),
        vec![PromptCommand::Restart {
            version: "1.2.0".to_owned()
        }]
    );
}

#[test]
fn tonight_is_the_next_local_hour_after_now() {
    let day = 86_400;
    assert_eq!(
        tonight(UpdateInstant(day + 3_600), 0, 2),
        UpdateInstant(day + 7_200)
    );
    assert_eq!(
        tonight(UpdateInstant(day + 10_800), 0, 2),
        UpdateInstant(2 * day + 7_200)
    );
    assert_eq!(
        tonight(UpdateInstant(day + 10_800), 3_600, 2),
        UpdateInstant(2 * day + 3_600)
    );
}

#[test]
fn on_quit_installs_when_the_app_quits_even_with_the_preference_off() {
    let mut prompt = UpdatePrompt::new(
        DeferralPolicy {
            install_on_quit: false,
            ..DeferralPolicy::default()
        },
        None,
    );
    ready(&mut prompt, "1.2.0", false);
    assert_eq!(
        defer(&mut prompt, Deferral::OnQuit),
        Vec::<PromptCommand>::new()
    );
    assert_eq!(
        prompt.handle(PromptEvent::QuitRequested),
        vec![PromptCommand::InstallOnQuit {
            version: "1.2.0".to_owned()
        }]
    );
}

#[test]
fn a_quit_installs_a_ready_update_only_with_the_preference_on() {
    let mut on = UpdatePrompt::default();
    ready(&mut on, "1.2.0", false);
    assert!(matches!(
        on.handle(PromptEvent::QuitRequested).as_slice(),
        [PromptCommand::InstallOnQuit { .. }]
    ));
    let mut off = UpdatePrompt::new(
        DeferralPolicy {
            install_on_quit: false,
            ..DeferralPolicy::default()
        },
        None,
    );
    ready(&mut off, "1.2.0", false);
    assert_eq!(
        off.handle(PromptEvent::QuitRequested),
        vec![PromptCommand::Quit]
    );
    assert_eq!(
        UpdatePrompt::default().handle(PromptEvent::QuitRequested),
        vec![PromptCommand::Quit]
    );
}

#[test]
fn a_required_update_counts_down_and_cannot_be_put_off() {
    let mut prompt = UpdatePrompt::default();
    let countdown = DeferralPolicy::default().required_countdown_secs;
    let commands = ready(&mut prompt, "2.0.0", true);
    assert!(commands.contains(&PromptCommand::ArmTimer {
        at: NOW.after(countdown)
    }));
    assert!(!prompt.can_defer());
    assert_eq!(
        defer(&mut prompt, Deferral::Later),
        Vec::<PromptCommand>::new()
    );
    assert_eq!(prompt.seconds_left(NOW.after(10)), Some(countdown - 10));
    assert_eq!(
        ready(&mut prompt, "2.0.0", true),
        Vec::<PromptCommand>::new()
    );
    assert_eq!(
        prompt.handle(PromptEvent::Tick {
            now: NOW.after(countdown)
        }),
        vec![PromptCommand::Restart {
            version: "2.0.0".to_owned()
        }]
    );
}

#[test]
fn a_deferred_update_that_becomes_required_starts_the_countdown() {
    let mut prompt = UpdatePrompt::default();
    ready(&mut prompt, "2.0.0", false);
    defer(&mut prompt, Deferral::Later);
    ready(&mut prompt, "2.0.0", true);
    assert!(matches!(prompt.state, PromptState::Countdown { .. }));
}

#[test]
fn a_failed_restart_offers_the_update_again_and_cleared_hides_the_pill() {
    let mut prompt = UpdatePrompt::default();
    ready(&mut prompt, "1.2.0", false);
    prompt.handle(PromptEvent::RestartNow);
    assert_eq!(
        ready(&mut prompt, "1.3.0", false),
        Vec::<PromptCommand>::new()
    );
    assert_eq!(
        prompt.handle(PromptEvent::RestartFailed),
        vec![PromptCommand::ShowPill {
            version: "1.2.0".to_owned(),
            required: false
        }]
    );
    assert_eq!(
        prompt.handle(PromptEvent::Cleared),
        vec![PromptCommand::HidePill]
    );
    assert_eq!(prompt.state, PromptState::Idle);
    assert_eq!(
        prompt.handle(PromptEvent::RestartNow),
        Vec::<PromptCommand>::new()
    );
}
