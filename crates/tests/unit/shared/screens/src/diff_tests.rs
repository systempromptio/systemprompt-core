use systemprompt_harness::client::screen::diff::{
    FileStatus, LineKind, Patch, Segment, Stat, fold_unchanged,
};

const MODIFIED: &str = "diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,3 @@ fn main
 one
-two
+deux
 three
";

#[test]
fn an_empty_text_is_an_empty_patch() {
    let patch = Patch::parse("");
    assert!(patch.is_empty());
    assert!(patch.stat().is_empty());
}

#[test]
fn a_modified_file_numbers_its_lines() {
    let patch = Patch::parse(MODIFIED);
    assert_eq!(patch.files.len(), 1);
    let file = &patch.files[0];
    assert_eq!(file.status, FileStatus::Modified);
    assert_eq!(file.display_path(), "src/lib.rs");
    let hunk = &file.hunks[0];
    assert_eq!(hunk.section, "fn main");
    let kinds: Vec<LineKind> = hunk.lines.iter().map(|line| line.kind).collect();
    assert_eq!(
        kinds,
        vec![
            LineKind::Context,
            LineKind::Removed,
            LineKind::Added,
            LineKind::Context
        ]
    );
    assert_eq!(hunk.lines[1].old_line, Some(2));
    assert_eq!(hunk.lines[1].new_line, None);
    assert_eq!(hunk.lines[2].new_line, Some(2));
    assert_eq!(hunk.lines[3].old_line, Some(3));
    assert_eq!(
        patch.stat(),
        Stat {
            added: 1,
            removed: 1
        }
    );
}

#[test]
fn added_deleted_renamed_and_binary_files_are_told_apart() {
    let text = "--- /dev/null
+++ b/new.txt
@@ -0,0 +1 @@
+hello
\\ No newline at end of file
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/old.rs b/new.rs
rename from old.rs
rename to new.rs
diff --git a/img.png b/img.png
Binary files a/img.png and b/img.png differ
";
    let patch = Patch::parse(text);
    let statuses: Vec<FileStatus> = patch.files.iter().map(|file| file.status).collect();
    assert_eq!(
        statuses,
        vec![
            FileStatus::Added,
            FileStatus::Deleted,
            FileStatus::Renamed,
            FileStatus::Modified
        ]
    );
    assert_eq!(patch.files[0].hunks[0].lines[1].kind, LineKind::NoNewline);
    assert_eq!(patch.files[1].display_path(), "gone.txt");
    assert_eq!(patch.files[2].old_path.as_deref(), Some("old.rs"));
    assert!(patch.files[3].binary);
    assert_eq!(
        patch.stat(),
        Stat {
            added: 1,
            removed: 1
        }
    );
}

#[test]
fn garbage_is_skipped() {
    let patch = Patch::parse("not a diff\n@@ broken @@\n");
    assert!(patch.is_empty());
}

#[test]
fn long_unchanged_runs_fold_and_short_ones_stay() {
    let mut text = String::from("--- a/f\n+++ b/f\n@@ -1,12 +1,12 @@\n-x\n+y\n");
    for n in 0..10 {
        text.push_str(&format!(" c{n}\n"));
    }
    let patch = Patch::parse(&text);
    let lines = &patch.files[0].hunks[0].lines;
    assert_eq!(lines.len(), 12);
    // A trailing run keeps no context after it, so everything past the lead
    // of three folds.
    assert_eq!(
        fold_unchanged(lines, 3, 4),
        vec![Segment::Lines(0..5), Segment::Folded(5..12)]
    );
    assert_eq!(fold_unchanged(lines, 3, 8), vec![Segment::Lines(0..12)]);
}
