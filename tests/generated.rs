//! The generated code (`tests/generated`): what the bundled templates generate for the example machines
//! (`tests/cases/examples`) and the UML conformance examples (`docs/conformance`), compared byte for byte. Each machine
//! is generated alone, with each template, as `fsm write <machine> -t <template>` would from its folder, through the
//! library: `tests/generated/<template>/<folder>/<Machine>/` holds the files it writes, and `issues.txt` what it
//! reports (warnings, or the errors for which nothing was generated). fsm's version and the generator hash are
//! replaced by `<version>` and `<generator-hash>`, so that a release doesn't change these files.
//!
//! After a change of the templates or of the code model: `FSM_UPDATE_GENERATED=1 cargo test --test generated`, then
//! review every changed file: the diff is the change of the generated code.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const TEMPLATES: [&str; 2] = ["sml", "ts"];
const FOLDERS: [&str; 2] = ["tests/cases/examples", "docs/conformance"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The machines of a folder, sorted, and every `.fsm` text of the folder (submachines are resolved within it).
fn machines(folder: &Path) -> (Vec<String>, HashMap<String, String>) {
    let mut names = Vec::new();
    let mut texts = HashMap::new();
    for e in std::fs::read_dir(folder).unwrap().flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        if let Some(name) = file.strip_suffix(".fsm") {
            names.push(name.to_string());
            let text = std::fs::read_to_string(e.path()).unwrap();
            texts.insert(folder.join(&file).to_string_lossy().into_owned(), text);
        }
    }
    names.sort();
    (names, texts)
}

/// What `fsm write <name>.fsm -t <template>` writes and reports, from `folder`: file name → content, `issues.txt`
/// included.
fn generate(folder: &Path, name: &str, texts: &HashMap<String, String>, template: &str) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(root().join("templates").join(format!("{template}.jinja"))).unwrap();
    let response = fsm_cli::run(fsm_cli::Request {
        cwd: Some(folder.to_string_lossy().into_owned()),
        files: texts.clone(),
        generate: vec![format!("{name}.fsm")],
        template: text,
        template_name: format!("{template}.jinja"),
    });
    let normalize = |s: &str, generator_hash: &str| {
        let s = s.replace(&format!("fsm {} ", fsm_cli::render::VERSION), "fsm <version> ");
        if generator_hash.is_empty() { s } else { s.replace(generator_hash, "<generator-hash>") }
    };
    let generator_hash = response.files.first().map_or(String::new(), |f| f.generator_hash.clone());
    let mut out = BTreeMap::new();
    let mut issues: Vec<String> =
        response.issues.iter().map(|i| format!("{}:{}: {}: {}", i.file, i.line, i.severity, i.message)).collect();
    if let Some(error) = &response.error {
        issues.push(format!("fsm: {error}"));
    }
    issues.push(format!("exit code {}", response.exit_code));
    out.insert("issues.txt".to_string(), issues.join("\n") + "\n");
    for f in &response.files {
        out.insert(f.path.clone(), normalize(&f.content, &generator_hash));
    }
    out
}

/// Every file under `dir`, by its path relative to it (`/`-separated).
fn files_under(dir: &Path) -> BTreeMap<String, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(&e.path(), &format!("{name}/"), out);
            } else {
                out.insert(name, std::fs::read_to_string(e.path()).unwrap().replace("\r\n", "\n"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, "", &mut out);
    out
}

#[test]
fn generates_the_expected_code() {
    let update = std::env::var("FSM_UPDATE_GENERATED").is_ok_and(|v| !v.is_empty());
    let expected_root = root().join("tests/generated");
    let mut failed = Vec::new();
    let mut generated = 0;
    for template in TEMPLATES {
        for folder in FOLDERS {
            let dir = root().join(folder);
            let (names, texts) = machines(&dir);
            let short = Path::new(folder).file_name().unwrap().to_string_lossy().into_owned();
            for name in &names {
                let files = generate(&dir, name, &texts, template);
                generated += usize::from(files.len() > 1);
                let expected_dir = expected_root.join(template).join(&short).join(name);
                if update {
                    let _ = std::fs::remove_dir_all(&expected_dir);
                    for (path, content) in &files {
                        let target = expected_dir.join(path);
                        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                        std::fs::write(target, content).unwrap();
                    }
                } else if files_under(&expected_dir) != files {
                    failed.push(format!("{template}/{short}/{name}"));
                }
            }
        }
    }
    // Most machines generate code with both templates: an empty result would compare equal to nothing.
    assert!(generated >= 40, "only {generated} machines generated code");
    assert!(
        failed.is_empty(),
        "generated differently from tests/generated (FSM_UPDATE_GENERATED=1 rewrites them, then review the diff): {failed:?}"
    );
}

/// A folder of tests/generated that no machine writes any more is left over: removed by FSM_UPDATE_GENERATED=1.
#[test]
fn no_leftover_expectations() {
    let update = std::env::var("FSM_UPDATE_GENERATED").is_ok_and(|v| !v.is_empty());
    let mut leftovers = Vec::new();
    for template in TEMPLATES {
        for folder in FOLDERS {
            let short = Path::new(folder).file_name().unwrap().to_string_lossy().into_owned();
            let (names, _) = machines(&root().join(folder));
            let dir = root().join("tests/generated").join(template).join(&short);
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !names.contains(&name) {
                    if update {
                        std::fs::remove_dir_all(e.path()).unwrap();
                    } else {
                        leftovers.push(format!("{template}/{short}/{name}"));
                    }
                }
            }
        }
    }
    assert!(leftovers.is_empty(), "no machine generates these (FSM_UPDATE_GENERATED=1 removes them): {leftovers:?}");
}
