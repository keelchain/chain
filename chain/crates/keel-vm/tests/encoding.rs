//! What is written into blocks keeps its encoding.
//!
//! An action, a proposal kind and an event are Borsh enums: each is
//! written as its position in the list. Moving, removing or inserting a
//! variant anywhere but the end silently re-labels everything after it, in
//! every block already on disk. So the order of these lists is frozen in
//! `fixtures/enum-order.txt`, and this test allows one change to it: new
//! variants at the end.
//!
//! When a variant is added, the test fails until the frozen list is
//! extended: run it once with `KEEL_WRITE_FIXTURES=1` and commit the file.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::PathBuf;

/// The variant names of `pub enum <name>` in a source file, in order.
fn variants(source: &str, name: &str) -> Vec<String> {
    let start = source
        .find(&format!("pub enum {name} {{"))
        .unwrap_or_else(|| panic!("enum {name} not found"));
    let mut depth = 0i32;
    let mut out = Vec::new();
    for line in source[start..].lines() {
        let trimmed = line.trim_start();
        // A variant is an identifier at the first level of the enum's
        // braces; comments and attributes are not.
        if depth == 1 && !trimmed.starts_with("//") && !trimmed.starts_with('#') {
            let ident: String = trimmed
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if ident.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                out.push(ident);
            }
        }
        // Braces, brackets and parentheses all nest a variant's body.
        for c in trimmed.split("//").next().unwrap_or("").chars() {
            match c {
                '{' | '(' | '[' => depth += 1,
                '}' | ')' | ']' => depth -= 1,
                _ => {}
            }
        }
        if depth == 0 && !out.is_empty() {
            break;
        }
    }
    out
}

/// One line per variant, `<enum> <variant>`, in order.
fn to_text(lists: &BTreeMap<String, Vec<String>>) -> String {
    lists
        .iter()
        .flat_map(|(name, variants)| variants.iter().map(move |v| format!("{name} {v}\n")))
        .collect()
}

fn from_text(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut lists: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for line in text.lines() {
        if let Some((name, variant)) = line.split_once(' ') {
            lists.entry(name.into()).or_default().push(variant.into());
        }
    }
    lists
}

fn current() -> BTreeMap<String, Vec<String>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let actions = std::fs::read_to_string(root.join("../keel-actions/src/action.rs")).unwrap();
    let receipt = std::fs::read_to_string(root.join("src/receipt.rs")).unwrap();
    BTreeMap::from([
        ("Action".to_string(), variants(&actions, "Action")),
        (
            "ProposalKind".to_string(),
            variants(&actions, "ProposalKind"),
        ),
        ("Event".to_string(), variants(&receipt, "Event")),
        ("VmError".to_string(), variants(&receipt, "VmError")),
    ])
}

#[test]
fn the_parser_reads_variants_and_nothing_else() {
    let source = r#"
pub enum Sample {
    /// A comment that says Unit, not a variant.
    Unit,
    Tuple(u8, Vec<(u8, u8)>),
    #[serde(rename = "x")]
    Struct {
        // Field, not Variant
        field: Option<[u8; 32]>,
    },
    Last,
}
pub enum Other { Nope }
"#;
    assert_eq!(
        variants(source, "Sample"),
        ["Unit", "Tuple", "Struct", "Last"]
    );
}

#[test]
fn variants_written_into_blocks_are_only_ever_appended() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/enum-order.txt");
    let now = current();
    // Sanity: the lists are the real ones.
    assert_eq!(now["Action"][0], "Transfer");
    assert!(now["Action"].len() > 60 && now["Event"].len() > 80);
    if !path.exists() {
        assert!(
            std::env::var_os("CI").is_none(),
            "{}: the recorded fixture is not in the repository; it is written on a developer's machine and committed",
            path.display()
        );
        std::fs::write(&path, to_text(&now)).unwrap();
    }
    let frozen = from_text(&std::fs::read_to_string(&path).unwrap());
    let mut grew = false;
    for (name, was) in &frozen {
        let is = &now[name];
        assert!(
            is.len() >= was.len() && is[..was.len()] == was[..],
            "{name}: the variants already on chain were moved, renamed or removed. \
             They keep their position for ever; a variant that is no longer wanted stays, refused. \
             First difference at position {}",
            was.iter()
                .zip(is.iter())
                .position(|(a, b)| a != b)
                .unwrap_or(is.len().min(was.len()))
        );
        grew |= is.len() > was.len();
    }
    if grew {
        if std::env::var_os("KEEL_WRITE_FIXTURES").is_some() {
            std::fs::write(&path, to_text(&now)).unwrap();
        } else {
            panic!(
                "a variant was appended: record it with KEEL_WRITE_FIXTURES=1 cargo test -p keel-vm --test encoding, and commit {}",
                path.display()
            );
        }
    }
}
