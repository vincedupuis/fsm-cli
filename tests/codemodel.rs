//! The code model as templates see it: machines of `tests/codemodel` (and the examples) generated through the library
//! with a template printing it as JSON.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every variable of the code model, as JSON.
const DUMP: &str = r#"{% filter file(machine.name ~ ".json") %}{{ {"machine": machine, "regions": regions, "topRegions": topRegions, "states": states, "events": events, "timers": timers, "signals": signals, "actions": actions, "conditions": conditions, "activities": activities, "transitions": transitions, "submachines": submachines, "entryPoints": entryPoints, "exitPoints": exitPoints, "start": start, "invariants": invariants, "features": features, "tables": tables} | tojson }}{% endfilter %}"#;

/// The code model of the machine `name` of `folder`.
fn code_model(folder: &Path, name: &str) -> Value {
    let mut files = HashMap::new();
    for e in std::fs::read_dir(folder).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == "fsm") {
            files.insert(e.path().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap());
        }
    }
    let r = fsm_cli::run(fsm_cli::Request {
        cwd: Some(folder.to_string_lossy().into_owned()),
        files,
        generate: vec![format!("{name}.fsm")],
        template: DUMP.to_string(),
        template_name: "dump.jinja".to_string(),
    });
    assert_eq!(r.exit_code, 0, "{:?}", r.issues.iter().map(|i| &i.message).collect::<Vec<_>>());
    serde_json::from_str(&r.files[0].content).unwrap()
}

/// `kind:name` of each vertex a transition goes through.
fn via(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| format!("{}:{}", x["kind"].as_str().unwrap(), x["name"].as_str().unwrap()))
        .collect()
}

#[test]
fn code_model_of_media_player() {
    let cm = code_model(&root().join("tests/cases/examples"), "MediaPlayer");
    assert_eq!(cm["machine"]["name"], "MediaPlayer");
    let timers: Vec<(String, u64)> = cm["timers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["name"].as_str().unwrap().to_string(), t["ms"].as_u64().unwrap()))
        .collect();
    assert_eq!(timers, [("Paused_after_5m".to_string(), 300000)]);
    assert_eq!(cm["activities"], serde_json::json!(["blinkLed"]));
    let features = &cm["features"];
    assert!(features["history"] == true && features["choices"] == true && features["timers"] == true);
    let eject =
        cm["transitions"].as_array().unwrap().iter().find(|t| t["label"] == "Stopped -> choice (eject)").unwrap();
    let kinds: Vec<&str> = eject["steps"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["exit", "transition", "choice"]);
}

#[test]
fn a_default_entry_through_a_fork_adds_nothing_to_the_via_of_other_transitions() {
    let cm = code_model(&root().join("tests/codemodel"), "ForkInit");
    let ways: Vec<(String, Vec<String>)> = cm["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["label"].as_str().unwrap().to_string(), via(&t["via"])))
        .collect();
    assert_eq!(ways, [("P -> X (go)".to_string(), vec![]), ("X -> A2 (dive)".to_string(), vec![])]);
}

/// WaysJunction and WaysChoice: P with regions A1 -a-> A2 and B1, S entered first, and the pseudostate p with S -e-> p,
/// [deep()] fork f into A2 and B1, [else] A2.
#[test]
fn each_way_through_a_junction_has_its_own_via() {
    let cm = code_model(&root().join("tests/codemodel"), "WaysJunction");
    let ways: Vec<(String, Vec<String>)> = cm["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["label"] == "S -> p (e)")
        .map(|t| (t["name"].as_str().unwrap().to_string(), via(&t["via"])))
        .collect();
    assert_eq!(
        ways,
        [
            ("S_e_p_1".to_string(), vec!["junction:p".to_string(), "fork:f".to_string()]),
            ("S_e_p_2".to_string(), vec!["junction:p".to_string()]),
        ]
    );
}

#[test]
fn a_choice_has_the_via_of_all_its_branches_and_each_branch_its_own() {
    let cm = code_model(&root().join("tests/codemodel"), "WaysChoice");
    let t = cm["transitions"].as_array().unwrap().iter().find(|t| t["label"] == "S -> p (e)").unwrap();
    assert_eq!(via(&t["via"]), ["choice:p", "fork:f"]);
    let choice = t["steps"].as_array().unwrap().iter().find(|s| s["kind"] == "choice").unwrap();
    let branches: Vec<(bool, Vec<String>)> = choice["branches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["isElse"].as_bool().unwrap(), via(&b["via"])))
        .collect();
    assert_eq!(branches, [(false, vec!["fork:f".to_string()]), (true, vec![])]);
}

/// A machine of every kind of content the model hash covers.
const HASHED: &str = r#"{
  "version": 1,
  "name": "Hash",
  "type": "behavioral",
  "documentation": "Doc",
  "initial": { "target": "A" },
  "elements": [
    {
      "name": "note",
      "type": "comment",
      "text": "a <note> & \"quotes\"",
      "anchors": [
        "A"
      ]
    },
    {
      "name": "A",
      "type": "state",
      "entry": "a()",
      "transitions": [
        { "type": "external", "trigger": "go", "guard": "ok()", "target": "B" },
        { "type": "external", "trigger": "tick", "target": "A" }
      ]
    },
    {
      "name": "B",
      "type": "state",
      "transitions": [
        { "type": "external", "trigger": "after(1s)", "action": "e()", "target": "A" }
      ],
      "initial": { "target": "C" },
      "elements": [
        { "name": "C", "type": "state" }
      ]
    }
  ]
}
"#;

/// The model hash of a machine's text, as templates get it (`machine.modelHash`), and as the files it generates carry it.
fn model_hash(text: &str) -> String {
    let r = fsm_cli::run(fsm_cli::Request {
        cwd: Some("/hash".to_string()),
        files: HashMap::from([("/hash/Hash.fsm".to_string(), text.to_string())]),
        generate: vec!["Hash.fsm".to_string()],
        template: r#"{% filter file("hash.txt") %}{{ machine.modelHash }}{% endfilter %}"#.to_string(),
        template_name: "hash.jinja".to_string(),
    });
    assert_eq!(r.exit_code, 0, "{:?}", r.issues.iter().map(|i| &i.message).collect::<Vec<_>>());
    let file = &r.files[0];
    assert_eq!(file.model_hash, file.content);
    assert!(file.content.len() == 16 && file.content.bytes().all(|b| b.is_ascii_hexdigit()), "{}", file.content);
    file.content.clone()
}

#[test]
fn the_model_hash_changes_with_the_model_and_not_with_the_formatting() {
    let hash = model_hash(HASHED);
    // The same model, written otherwise: line ends, indentation, field order, escapes, $schema.
    let compact: String = HASHED.lines().map(str::trim).collect();
    for (what, text) in [
        ("CRLF line ends", HASHED.replace('\n', "\r\n")),
        ("no indentation", compact),
        (
            "field order",
            HASHED.replace("\"version\": 1,\n  \"name\": \"Hash\",", "\"name\": \"Hash\",\n  \"version\": 1,"),
        ),
        ("escapes", HASHED.replace("\"name\": \"Hash\"", "\"name\": \"\\u0048ash\"")),
        ("$schema", HASHED.replacen("{\n", "{\n  \"$schema\": \"fsm.schema.json\",\n", 1)),
    ] {
        assert_ne!(text, HASHED, "{what}");
        assert_eq!(model_hash(&text), hash, "{what}");
    }
    // Every change of the model changes it.
    let mut seen = vec![hash];
    for (what, old, new) in [
        ("a state's name", "\"C\"", "\"C2\""),
        ("an entry behavior", "\"a()\"", "\"b()\""),
        ("a guard", "\"ok()\"", "\"!ok()\""),
        ("a trigger", "\"trigger\": \"go\"", "\"trigger\": \"go, run\""),
        (
            "a transition's kind",
            "{ \"type\": \"external\", \"trigger\": \"tick\", \"target\": \"A\" }",
            "{ \"type\": \"internal\", \"trigger\": \"tick\" }",
        ),
        (
            "a stereotype",
            "\"name\": \"A\",\n      \"type\": \"state\",",
            "\"name\": \"A\",\n      \"type\": \"state\",\n      \"stereotype\": \"Critical\",",
        ),
        ("a comment", "a <note>", "another <note>"),
        ("the documentation", "\"Doc\"", "\"Other doc\""),
        ("the machine's name", "\"name\": \"Hash\"", "\"name\": \"Hash2\""),
    ] {
        assert!(HASHED.contains(old), "{what}");
        let hash = model_hash(&HASHED.replace(old, new));
        assert!(!seen.contains(&hash), "{what}: the model hash didn't change");
        seen.push(hash);
    }
}

#[test]
fn each_generated_file_carries_the_model_hash_of_its_own_file() {
    let folder = root().join("tests/cases/examples");
    let files: HashMap<String, String> = ["Order.fsm", "Payment.fsm"]
        .iter()
        .map(|f| (folder.join(f).to_string_lossy().into_owned(), std::fs::read_to_string(folder.join(f)).unwrap()))
        .collect();
    let hash_of = |name: &str| {
        let r = fsm_cli::run(fsm_cli::Request {
            cwd: Some(folder.to_string_lossy().into_owned()),
            files: files.clone(),
            generate: vec![name.to_string()],
            template: r#"{% filter file("hash.txt") %}{{ machine.modelHash }}{% endfilter %}"#.to_string(),
            template_name: "hash.jinja".to_string(),
        });
        r.files[0].content.clone()
    };
    let (order, payment) = (hash_of("Order.fsm"), hash_of("Payment.fsm"));
    assert_ne!(order, payment);
    let r = fsm_cli::run(fsm_cli::Request {
        cwd: Some(folder.to_string_lossy().into_owned()),
        files: files.clone(),
        generate: vec!["Order.fsm".to_string(), "Payment.fsm".to_string()],
        template: std::fs::read_to_string(root().join("templates/ts.jinja")).unwrap(),
        template_name: "ts.jinja".to_string(),
    });
    assert_eq!(r.exit_code, 0);
    // Order uses Payment as a submachine: generated together, each file carries its own machine's file's hash.
    assert_eq!(r.files.len(), 4);
    for f in &r.files {
        let (source, hash) =
            if f.path.starts_with("Order") { ("Order.fsm", &order) } else { ("Payment.fsm", &payment) };
        assert_eq!(f.source, source, "{}", f.path);
        assert_eq!(&f.model_hash, hash, "{}", f.path);
        let header = format!(
            "// Generated by fsm {} from {source} with ts.jinja (model hash {hash}, ",
            env!("CARGO_PKG_VERSION")
        );
        assert!(f.content.starts_with(&header), "{}: {}", f.path, f.content.lines().next().unwrap_or_default());
    }
}
