use systemprompt_update::ReleaseManifest;

#[test]
fn a_feed_without_notes_still_parses() {
    let manifest: ReleaseManifest = serde_json::from_value(serde_json::json!({
        "version": "1.2.3",
        "sha256": "ab".repeat(32),
        "size": 10,
        "notes_url": "https://example.test/notes",
    }))
    .expect("an old feed parses");
    assert_eq!(manifest.notes, None);
    assert_eq!(
        manifest.notes_url.as_deref(),
        Some("https://example.test/notes")
    );
}

#[test]
fn a_feed_with_notes_carries_them() {
    let manifest: ReleaseManifest = serde_json::from_value(serde_json::json!({
        "version": "1.2.3",
        "sha256": "ab".repeat(32),
        "size": 10,
        "notes": "## What's new\n\n- Faster sync",
    }))
    .expect("a feed with notes parses");
    assert_eq!(
        manifest.notes.as_deref(),
        Some("## What's new\n\n- Faster sync")
    );
    assert_eq!(manifest.notes_url, None);
}

#[test]
fn absent_notes_are_not_written_to_the_wire() {
    let manifest = ReleaseManifest {
        version: "1.2.3".to_owned(),
        sha256: "ab".repeat(32),
        size: 10,
        notes_url: None,
        notes: None,
        rollout: None,
    };
    let json = serde_json::to_value(&manifest).expect("serialise");
    assert!(json.get("notes").is_none());
    assert!(json.get("notes_url").is_none());
    let round: ReleaseManifest = serde_json::from_value(json).expect("round trip");
    assert_eq!(round, manifest);
}
