//! The README's signature block names only signatures the crate declares.

use std::fs;
use std::path::{Path, PathBuf};

fn crate_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../app/mobile")
}

fn sources(dir: &Path, into: &mut String) {
    for entry in fs::read_dir(dir).expect("a source directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            into.push_str(&fs::read_to_string(&path).expect("a source file"));
        }
    }
}

fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>()
        .replace(",)", ")")
}

#[test]
fn every_readme_signature_is_declared_in_the_source() {
    let readme = fs::read_to_string(crate_dir().join("README.md")).expect("the README");
    let block = readme
        .split("```rust")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("a signature block");
    let mut source = String::new();
    sources(&crate_dir().join("src"), &mut source);
    let source = squeezed(&source);

    let signatures: Vec<&str> = block
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("pub "))
        .collect();
    assert!(signatures.len() > 40);
    for signature in signatures {
        assert!(
            source.contains(&squeezed(signature)),
            "the README names a signature the crate does not declare: {signature}"
        );
    }
}
