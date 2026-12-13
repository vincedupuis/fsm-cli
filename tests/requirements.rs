//! The requirements (`docs/REQUIREMENTS.md`) and their evidence: every requirement names evidence that exists (a test,
//! `<file>::<function>`, that is a `#[test]` function of that file, or a file or folder of the repository), and every
//! integration test (`#[test]` in `tests/*.rs`, this file's aside) and every script of `tests/behaviour/scripts` is
//! named by a requirement, or, for a script, by a rule of `tests/uml-semantics.md` when a requirement names that list.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const PREFIXES: [&str; 6] = ["FMT", "VAL", "CLI", "TPL", "GEN", "SEM"];
/// UML's run-time rules, each with the behaviour scripts showing it.
const SEMANTICS: &str = "tests/uml-semantics.md";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The names of the `#[test]` functions of a Rust file (attributes such as `#[ignore]` may stand between).
fn tests_of(text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut is_test = false;
    for line in text.lines().map(str::trim) {
        if line == "#[test]" {
            is_test = true;
        } else if is_test && line.starts_with("#[") {
            continue;
        } else if is_test {
            if let Some(name) = line.strip_prefix("fn ").and_then(|rest| rest.split('(').next()) {
                names.insert(name.to_string());
            }
            is_test = false;
        }
    }
    names
}

/// Every file under `dir` with the extension `ext`, as a path relative to the repository (`/`-separated).
fn files_under(dir: &Path, ext: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.is_dir() {
            files_under(&path, ext, out);
        } else if path.extension().is_some_and(|x| x == ext) {
            let relative = path.strip_prefix(root()).unwrap();
            out.push(relative.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
        }
    }
}

#[test]
fn every_requirement_has_evidence_and_every_test_a_requirement() {
    let text = std::fs::read_to_string(root().join("docs/REQUIREMENTS.md")).unwrap();
    struct Requirement {
        id: String,
        verified: bool,
        evidence: Vec<String>,
    }
    let mut requirements: Vec<Requirement> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    // The requirement whose lines these are: none after a section's heading, until the next requirement.
    let mut current: Option<usize> = None;
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("### ") {
            let id = heading.split_once(": ").map_or(heading, |(id, _)| id).to_string();
            let well_formed = id.split_once('-').is_some_and(|(prefix, n)| {
                PREFIXES.contains(&prefix)
                    && !n.is_empty()
                    && n.bytes().all(|b| b.is_ascii_digit())
                    && !n.starts_with('0')
            });
            if !well_formed || !heading.contains(": ") {
                problems.push(format!("'{heading}': not '<ID>: <title>' with an ID {}-<number>", PREFIXES.join("|")));
            }
            if requirements.iter().any(|r| r.id == id) {
                problems.push(format!("{id}: two requirements"));
            }
            requirements.push(Requirement { id, verified: false, evidence: Vec::new() });
            current = Some(requirements.len() - 1);
        } else if line.starts_with("## ") {
            current = None;
        } else if let Some(r) = current.map(|i| &mut requirements[i]) {
            if line == "Verified by:" {
                if r.verified {
                    problems.push(format!("{}: two 'Verified by:' lines", r.id));
                }
                r.verified = true;
            } else if r.verified
                && let Some(rest) = line.strip_prefix("- `")
            {
                match rest.split_once('`') {
                    Some((item, after)) if after.is_empty() || after.starts_with(": ") => {
                        r.evidence.push(item.to_string())
                    }
                    _ => problems.push(format!("{}: unreadable line '{line}'", r.id)),
                }
            }
        }
    }
    assert!(requirements.len() >= 30, "{} requirements", requirements.len());

    // Every item names something that exists: a test of that file, or a file or folder.
    let mut named: BTreeSet<String> = BTreeSet::new();
    let mut tests_by_file: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in &requirements {
        if !r.verified {
            problems.push(format!("{}: no 'Verified by:' line", r.id));
        } else if r.evidence.is_empty() {
            problems.push(format!("{}: no evidence", r.id));
        }
        for item in &r.evidence {
            named.insert(item.clone());
            if let Some((file, function)) = item.split_once("::") {
                let tests = tests_by_file.entry(file.to_string()).or_insert_with(|| {
                    std::fs::read_to_string(root().join(file)).map(|t| tests_of(&t)).unwrap_or_default()
                });
                if !tests.contains(function) {
                    problems.push(format!("{}: {file} has no test '{function}'", r.id));
                }
            } else if !root().join(item).exists() {
                problems.push(format!("{}: {item} doesn't exist", r.id));
            }
        }
    }

    // A requirement naming tests/uml-semantics.md names the scripts of its rules (tests/behaviour.rs::uml_semantics
    // checks that they exist).
    if named.contains(SEMANTICS) {
        let list = std::fs::read_to_string(root().join(SEMANTICS)).unwrap();
        for line in list.lines() {
            if let Some(script) = line.strip_prefix("- `").and_then(|s| s.strip_suffix('`')) {
                named.insert(script.to_string());
            }
        }
    }

    // Every integration test and every script written by hand is named.
    let mut files = Vec::new();
    for e in std::fs::read_dir(root().join("tests")).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".rs") && name != "requirements.rs" {
            files.push(format!("tests/{name}"));
        }
    }
    files.sort();
    let mut traced = 0;
    for file in &files {
        for test in tests_of(&std::fs::read_to_string(root().join(file)).unwrap()) {
            traced += 1;
            if !named.contains(&format!("{file}::{test}")) {
                problems.push(format!("{file}::{test}: named by no requirement"));
            }
        }
    }
    let mut scripts = Vec::new();
    files_under(&root().join("tests/behaviour/scripts"), "script", &mut scripts);
    scripts.sort();
    for script in &scripts {
        traced += 1;
        if !named.contains(script) {
            problems.push(format!("{script}: named by no requirement"));
        }
    }
    assert!(traced >= 20, "{traced} tests and scripts");
    assert!(problems.is_empty(), "docs/REQUIREMENTS.md:\n{}", problems.join("\n"));
}

#[test]
fn tests_of_finds_test_functions_only() {
    let text = "#[test]\nfn a() {}\n\nfn helper() {}\n\n#[test]\n#[ignore]\nfn b() {}\n    #[test]\n    fn c() {}\n";
    assert_eq!(tests_of(text), ["a", "b", "c"].map(String::from).into_iter().collect());
}
