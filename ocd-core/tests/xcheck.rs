//! The engine's half of the editor/engine agreement check.
//!
//! `tools/editor.html` re-implements prefab validation and share-link encoding
//! in JavaScript, so a player gets feedback while drawing. If the two ever
//! drift, the editor would happily export a dungeon the game then refuses — the
//! worst possible experience for someone who just spent an hour drawing it.
//!
//! `tools/xcheck/expected.tsv` is the contract. This test holds the Rust side
//! to it; `tools/xcheck/check_editor.js` holds the JavaScript side to the same
//! file. Neither side is the reference for the other.

use ocd_core::{prefab, share};
use std::path::PathBuf;

fn xcheck_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/xcheck")
}

fn verdict(text: &str) -> String {
    match prefab::parse(text) {
        Err(e) => format!("PARSE:{e}"),
        Ok(p) => {
            let issues: Vec<String> = prefab::validate(&p).iter().map(|i| i.to_string()).collect();
            if issues.is_empty() {
                "valid".into()
            } else {
                issues.join(" | ")
            }
        }
    }
}

#[test]
fn the_engine_matches_the_shared_contract() {
    let dir = xcheck_dir();
    let vectors = std::fs::read_to_string(dir.join("vectors.txt")).unwrap();
    let expected = std::fs::read_to_string(dir.join("expected.tsv")).unwrap();

    let mut want = std::collections::HashMap::new();
    for line in expected.lines().filter(|l| !l.is_empty()) {
        let mut f = line.splitn(3, '\t');
        let (label, v, code) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
        want.insert(label.to_string(), (v.to_string(), code.to_string()));
    }

    let mut checked = 0;
    for block in vectors.split("@@@\n") {
        let (label, text) = block.split_once('\n').unwrap();
        let label = label.trim();
        let (v, code) = want
            .get(label)
            .unwrap_or_else(|| panic!("{label}: missing from expected.tsv"));
        assert_eq!(&verdict(text), v, "{label}: validation verdict changed");
        assert_eq!(
            &share::encode(text),
            code,
            "{label}: share encoding changed"
        );
        checked += 1;
    }
    assert_eq!(
        checked,
        want.len(),
        "vectors.txt and expected.tsv disagree on the set"
    );
}
