//! A session's title from its first prompt.

use systemprompt_agent_runs::opening_title;

#[test]
fn the_first_line_names_the_session() {
    assert_eq!(
        opening_title("Draft the   quarterly\tnotes\nand send them").as_deref(),
        Some("Draft the quarterly notes")
    );
}

#[test]
fn a_leading_marker_line_is_skipped() {
    assert_eq!(
        opening_title("[context: Schedules]\n\nWhat runs tonight?").as_deref(),
        Some("What runs tonight?")
    );
    assert_eq!(opening_title("[a]\n[b]\nAsk").as_deref(), Some("Ask"));
    assert_eq!(
        opening_title("Compare [a] and [b]").as_deref(),
        Some("Compare [a] and [b]")
    );
}

#[test]
fn a_long_line_is_cut_on_a_word_with_an_ellipsis() {
    let prompt = "word ".repeat(40);
    let title = opening_title(&prompt).expect("titled");
    assert!(title.ends_with('\u{2026}'));
    assert!(title.chars().count() <= 61);
    assert!(!title.contains("  "));
}

#[test]
fn a_long_word_is_cut_on_a_char_boundary() {
    let prompt = "\u{e9}".repeat(100);
    let title = opening_title(&prompt).expect("titled");
    assert_eq!(title.chars().count(), 61);
}

#[test]
fn a_prompt_without_words_has_no_title() {
    assert_eq!(opening_title(""), None);
    assert_eq!(opening_title("  \n\t\n"), None);
    assert_eq!(opening_title("[context: Home]"), None);
}
