//! Host-side git runs only from `workspace/isolation/git.rs`, and only with
//! the subcommands listed here: none of them honours `diff.external`,
//! `textconv` or merge drivers, which are the only single-word programs git
//! hands path arguments, and the confined git's dynamic-loader residual is
//! accepted only while none of those is ever called. Any other subcommand,
//! or an argument list not built from literals, fails this test.

use std::path::{Path, PathBuf};

const ALLOWED: [&str; 7] = [
    "worktree",
    "branch",
    "rev-parse",
    "rev-list",
    "status",
    "config",
    "--exec-path",
];
const BUILDERS: [&str; 3] = [
    "git::args(&[",
    "query\n        .extend([",
    "vec![OsString::from(",
];
const SPAWNS: [&str; 2] = ["from(\"git\")", "new(\"git\")"];

fn engine() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../domain/engine/src")
}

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

fn first_literal(rest: &str) -> Option<&str> {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('"')?;
    rest.split('"').next()
}

#[test]
fn git_is_spawned_only_from_the_isolation_git_module() {
    let mut found = Vec::new();
    sources(&engine(), &mut found);
    assert!(!found.is_empty(), "no sources under {}", engine().display());
    let offending: Vec<_> = found
        .iter()
        .filter(|path| !path.ends_with("workspace/isolation/git.rs"))
        .filter(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            SPAWNS.iter().any(|spawn| text.contains(spawn))
        })
        .collect();
    assert!(offending.is_empty(), "{offending:#?}");
}

#[test]
fn host_side_git_runs_only_allowed_subcommands() {
    let mut found = Vec::new();
    for dir in ["workspace/isolation", "run/start"] {
        sources(&engine().join(dir), &mut found);
    }
    let mut seen = 0;
    let mut offending = Vec::new();
    for path in found {
        let text = std::fs::read_to_string(&path).unwrap();
        for builder in BUILDERS {
            for (at, _) in text.match_indices(builder) {
                seen += 1;
                let named = first_literal(&text[at + builder.len()..]);
                if !named.is_some_and(|name| ALLOWED.contains(&name)) {
                    offending.push(format!("{}: {named:?}", path.display()));
                }
            }
        }
    }
    assert!(seen > 0, "no git argument lists found");
    assert!(offending.is_empty(), "{offending:#?}");
}
