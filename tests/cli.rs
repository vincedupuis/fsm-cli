//! The `fsm` program as a process: commands, exit codes, `fsm write` giving the files the library gives, the refusal
//! of old files, problems reported with their file and line, `fsm check`, `fsm export`, and the model hash.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MACHINE: &str = r#"{
  "version": 1,
  "name": "Lamp",
  "type": "behavioral",
  "initial": { "target": "Off" },
  "elements": [
    {
      "name": "Off",
      "type": "state",
      "transitions": [
        { "type": "external", "trigger": "press", "target": "On" }
      ]
    },
    {
      "name": "On",
      "type": "state",
      "transitions": [
        { "type": "external", "trigger": "press", "target": "Off" }
      ]
    }
  ]
}
"#;

fn fsm(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fsm")).args(args).current_dir(dir).output().unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// A new, empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fsm-cli-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn commands() {
    let dir = folder("commands");
    let o = fsm(&dir, &[]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(stderr(&o), "fsm: No command given.\nRun 'fsm --help' for usage.\n");

    let o = fsm(&dir, &["Lamp.fsm", "-t", "ts"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(stderr(&o), "fsm: Unknown command 'Lamp.fsm'.\nRun 'fsm --help' for usage.\n");

    for args in [
        &["-h"][..],
        &["write", "--help"],
        &["write"],
        &["check", "--help"],
        &["check"],
        &["export", "--help"],
        &["export"],
    ] {
        let o = fsm(&dir, args);
        assert_eq!(o.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&o.stdout).starts_with("Usage: fsm "));
    }
    let o = fsm(&dir, &["-v"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), format!("{}\n", env!("CARGO_PKG_VERSION")));

    let o = fsm(&dir, &["write", "Lamp.fsm"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(stderr(&o), "fsm: Missing --template.\nRun 'fsm write --help' for usage.\n");
}

#[test]
fn handlebars_templates_are_refused() {
    let dir = folder("hbs");
    std::fs::write(dir.join("Lamp.fsm"), MACHINE).unwrap();
    std::fs::write(dir.join("ts.hbs"), "{{#file \"a\"}}{{/file}}").unwrap();
    let o = fsm(&dir, &["write", "Lamp.fsm", "-t", "ts.hbs"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).starts_with("fsm: ts.hbs is a Handlebars template: they are no longer supported."));
    assert!(!dir.join("Lamp.ts").exists());
}

#[test]
fn write_and_check() {
    let dir = folder("write");
    std::fs::write(dir.join("Lamp.fsm"), MACHINE).unwrap();
    let o = fsm(&dir, &["write", "*.fsm", "-t", "ts", "-o", "out"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "wrote out/LampActions.ts\nwrote out/Lamp.ts\n");

    // The library gives the same files from the same input.
    let template = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/ts.jinja")).unwrap();
    let request = serde_json::json!({
        "cwd": dir.to_string_lossy(),
        "files": { "Lamp.fsm": MACHINE },
        "generate": ["Lamp.fsm"],
        "template": template,
        "templateName": "ts.jinja",
    });
    let response: serde_json::Value =
        serde_json::from_slice(&fsm_cli::run_json(&serde_json::to_vec(&request).unwrap())).unwrap();
    assert_eq!(response["exitCode"], 0);
    let files = response["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    for f in files {
        let written = std::fs::read_to_string(dir.join("out").join(f["path"].as_str().unwrap())).unwrap();
        assert_eq!(written, f["content"].as_str().unwrap());
    }

    let o = fsm(&dir, &["write", "Lamp.fsm", "-t", "ts", "-o", "out", "--check"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    // Indentation, field order and escapes don't change the model hash: the files are up to date.
    let compact = MACHINE
        .replace("\n", "")
        .replace("  ", "")
        .replace(r#""version": 1, "name": "Lamp""#, r#""name": "Lamp", "version": 1"#);
    std::fs::write(dir.join("Lamp.fsm"), compact.replace("Off", "\\u004fff")).unwrap();
    let o = fsm(&dir, &["write", "Lamp.fsm", "-t", "ts", "-o", "out", "--check"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    // The template's line ends don't change the generator hash (a checkout on Windows may convert them)...
    std::fs::write(dir.join("crlf.jinja"), template.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    let o = fsm(&dir, &["write", "Lamp.fsm", "-t", "crlf.jinja", "-o", "out", "--check"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    // ... but another template does: the files are out of date, at the line of the generator hash.
    std::fs::write(dir.join("other.jinja"), template.replacen("{#-", "{# another version #}\n{#-", 1)).unwrap();
    let o = fsm(&dir, &["write", "Lamp.fsm", "-t", "other.jinja", "-o", "out", "--check"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        stderr(&o).starts_with(
            "out/LampActions.ts:1: error: Out of date: generated by another version of fsm or of the template"
        ),
        "{}",
        stderr(&o)
    );
    assert!(stderr(&o).ends_with("fsm: 2 generated files are missing or out of date.\n"), "{}", stderr(&o));
    std::fs::write(dir.join("Lamp.fsm"), MACHINE.replace("\"On\"", "\"Lit\"")).unwrap();
    let o = fsm(&dir, &["write", "Lamp.fsm", "-t", "ts", "-o", "out", "--check"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).ends_with("fsm: 2 generated files are missing or out of date.\n"), "{}", stderr(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn old_files_are_refused() {
    let dir = folder("old");
    let old = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xmi:XMI xmi:version=\"20131001\"/>\n";
    std::fs::write(dir.join("Old.fsm"), old).unwrap();
    let o = fsm(&dir, &["write", "Old.fsm", "-t", "ts", "-o", "out"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(stderr(&o), "fsm: Old.fsm is in the old XMI format: fsm reads the JSON format only.\n");
    // A machine using a submachine still in the old format: that file is named.
    std::fs::write(
        dir.join("Main.fsm"),
        MACHINE.replace(r#""type": "state","#, r#""type": "state", "submachine": "Old.fsm","#),
    )
    .unwrap();
    let o = fsm(&dir, &["write", "Main.fsm", "-t", "ts", "-o", "out"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(stderr(&o), "fsm: Old.fsm is in the old XMI format: fsm reads the JSON format only.\n");
    assert!(!dir.join("out").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn problems_with_file_and_line() {
    let dir = folder("problems");
    // A wrong shape: every problem, nothing generated.
    std::fs::write(dir.join("Bad.fsm"), MACHINE.replace(r#""trigger": "press", "target": "On""#, r#""gaurd": "x()""#))
        .unwrap();
    let o = fsm(&dir, &["write", "Bad.fsm", "-t", "ts", "-o", "out"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        stderr(&o),
        "Bad.fsm:11: error: Unknown field 'gaurd' in a transition.\n\
         Bad.fsm:11: error: Missing field 'target' in a transition.\n\
         fsm: 2 errors in the state machine; nothing was generated.\n"
    );
    // Not JSON.
    std::fs::write(dir.join("Bad.fsm"), "{\n  \"version\": 1,\n}\n").unwrap();
    let o = fsm(&dir, &["write", "Bad.fsm", "-t", "ts", "-o", "out"]);
    assert_eq!(
        stderr(&o),
        "Bad.fsm:3: error: Unexpected character '}'.\nfsm: 1 error in the state machine; nothing was generated.\n"
    );
    // The right shape, a reference that names nothing: a validation error at its line.
    std::fs::write(
        dir.join("Bad.fsm"),
        MACHINE.replace(
            r#""target": "Off" }
      ]"#,
            r#""target": "Of" }
      ]"#,
        ),
    )
    .unwrap();
    let o = fsm(&dir, &["write", "Bad.fsm", "-t", "ts", "-o", "out"]);
    assert_eq!(
        stderr(&o),
        "Bad.fsm:18: error: Transition target 'Of' does not exist.\nfsm: 1 error in the state machine; nothing was generated.\n"
    );
    assert!(!dir.join("out").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_validates_without_writing() {
    let dir = folder("check");
    std::fs::write(dir.join("Lamp.fsm"), MACHINE).unwrap();
    let o = fsm(&dir, &["check", "*.fsm"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(stderr(&o), "");
    assert_eq!(String::from_utf8_lossy(&o.stdout), "");
    // The problems fsm write reports, without its "nothing was generated".
    std::fs::write(dir.join("Bad.fsm"), MACHINE.replace(r#""target": "On""#, r#""target": "Onn""#)).unwrap();
    let o = fsm(&dir, &["check", "Lamp.fsm", "Bad.fsm"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        stderr(&o),
        "Bad.fsm:11: error: Transition target 'Onn' does not exist.\n\
         Bad.fsm:14: error: State 'On' can never be entered.\n\
         fsm: 2 errors in the state machines.\n"
    );
    let o = fsm(&dir, &["check", "Missing.fsm"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(stderr(&o), "fsm: Missing.fsm does not exist or cannot be read.\n");
    let o = fsm(&dir, &["check", "m/*.fsm"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(stderr(&o), "fsm: No files match 'm/*.fsm'.\nRun 'fsm check --help' for usage.\n");
    std::fs::write(dir.join("Old.fsm"), "<?xml version=\"1.0\"?>\n<xmi:XMI/>\n").unwrap();
    let o = fsm(&dir, &["check", "Old.fsm"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(stderr(&o), "fsm: Old.fsm is in the old XMI format: fsm reads the JSON format only.\n");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_draws_svg_and_png() {
    let dir = folder("export");
    std::fs::write(dir.join("Lamp.fsm"), MACHINE).unwrap();
    let layout = "{\n  \"version\": 1,\n  \"elements\": [\n    { \"name\": \"Off\", \"x\": 80, \"y\": 20 },\n    { \"name\": \"Ghost\" }\n  ]\n}\n";
    std::fs::write(dir.join("Lamp.fsm.layout"), layout).unwrap();
    let o = fsm(&dir, &["export", "Lamp.fsm", "-o", "Lamp.svg"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "wrote Lamp.svg\n");
    assert_eq!(stderr(&o), "Lamp.fsm.layout:5: warning: 'Lamp' has no element 'Ghost' in the model.\n");
    let svg = std::fs::read_to_string(dir.join("Lamp.svg")).unwrap();
    assert_eq!(svg, fsm_cli::svg::draw(MACHINE, Some(layout)).unwrap());
    let o = fsm(&dir, &["export", "Lamp.fsm", "--out", "Lamp.png"]);
    assert_eq!(o.status.code(), Some(0), "{}", stderr(&o));
    let png = std::fs::read(dir.join("Lamp.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    // Twice the SVG's size.
    let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    let width: f64 = svg.split("width=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
    assert_eq!(size(16) as f64, width * 2.0);

    std::fs::write(dir.join("Bad.fsm"), "{ \"version\": 1 }\n").unwrap();
    let o = fsm(&dir, &["export", "Bad.fsm", "-o", "Bad.svg"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).ends_with("fsm: Bad.fsm can't be read; nothing was written.\n"), "{}", stderr(&o));
    let o = fsm(&dir, &["export", "Lamp.fsm", "-o", "Lamp.pdf"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(
        stderr(&o),
        "fsm: The image must be a .svg or .png file: Lamp.pdf.\nRun 'fsm export --help' for usage.\n"
    );
    assert!(!dir.join("Bad.svg").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
