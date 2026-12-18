//! **The quality files the pass reads must parse.** A single unescaped quote in
//! the repository's false-positive declarations made the checker skip the whole
//! file (« illisible
//! … aucun faux positif appliqué ») and some 120 declared findings came back on
//! the next pass, the reason for each still sitting in a file nobody read.
//! Parsing them here turns that into a red test on the commit that breaks them.

use std::path::Path;

#[test]
fn the_qcheck_config_files_are_valid_toml() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in [".qcheck-false-positives.toml", ".qcheck.toml"] {
        let path = repo.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Err(e) = text.parse::<toml::Table>() {
            panic!("{name} does not parse, so qcheck ignores ALL of it: {e}");
        }
    }
}

#[test]
fn every_declared_false_positive_names_its_finding_and_its_reason() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.qcheck-false-positives.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let table: toml::Table = text.parse().expect("parsed by the test above");
    let entries = table
        .get("false_positive")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for e in &entries {
        for key in ["id", "rule", "file", "reason"] {
            assert!(
                e.get(key)
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.trim().is_empty()),
                "a false_positive entry has no `{key}`: {e:?}"
            );
        }
    }
}
