//! Host-side git in the isolation module and the start path never runs a
//! command that honours `diff.external`, `textconv` or merge drivers: those
//! are the only single-word programs git hands path arguments, and the
//! confined git's dynamic-loader residual is accepted only while none of them
//! is ever called. This scans the sources for the names of such commands.

use std::path::{Path, PathBuf};

const FORBIDDEN: [&str; 22] = [
    "diff",
    "log",
    "show",
    "merge",
    "cherry-pick",
    "rebase",
    "blame",
    "annotate",
    "format-patch",
    "am",
    "apply",
    "grep",
    "cat-file",
    "difftool",
    "mergetool",
    "range-diff",
    "stash",
    "pull",
    "revert",
    "whatchanged",
    "--textconv",
    "--ext-diff",
];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn no_host_side_git_call_honours_external_diff_textconv_or_merge_drivers() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../domain/engine/src");
    let mut found = Vec::new();
    for dir in ["workspace/isolation", "run/start"] {
        sources(&engine.join(dir), &mut found);
    }
    assert!(!found.is_empty(), "no sources under {}", engine.display());
    let mut offending = Vec::new();
    for path in found {
        let text = std::fs::read_to_string(&path).unwrap();
        for name in FORBIDDEN {
            if text.contains(&format!("\"{name}\"")) {
                offending.push(format!("{}: {name}", path.display()));
            }
        }
    }
    assert!(offending.is_empty(), "{offending:#?}");
}
