//! The template language and what the bundled `sml` template reports: machines of `tests/templates` generated through
//! the library, as `fsm write` would from that folder.

use std::collections::HashMap;
use std::path::PathBuf;

use fsm_cli::{Request, Response};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `fsm write <machines> -t <template>` from `tests/templates`, with a template's text.
fn generate(machines: &[&str], template: &str) -> Response {
    let folder = root().join("tests/templates");
    let mut files = HashMap::new();
    for e in std::fs::read_dir(&folder).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == "fsm") {
            files.insert(e.path().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap());
        }
    }
    fsm_cli::run(Request {
        cwd: Some(folder.to_string_lossy().into_owned()),
        files,
        generate: machines.iter().map(|m| format!("{m}.fsm")).collect(),
        template: template.to_string(),
        template_name: "test.jinja".to_string(),
    })
}

/// The same with the bundled `sml` template.
fn generate_sml(machines: &[&str]) -> Response {
    generate(machines, &std::fs::read_to_string(root().join("templates/sml.jinja")).unwrap())
}

fn messages(r: &Response, severity: &str) -> Vec<String> {
    r.issues.iter().filter(|i| i.severity == severity).map(|i| i.message.clone()).collect()
}

fn file<'a>(r: &'a Response, path: &str) -> &'a str {
    &r.files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no {path}")).content
}

#[test]
fn front_matter_is_the_config_variable() {
    let template = "---\nlang: cpp # comment\nguard:\n  prefix: \"a_.\"\nkeywords: [signals, \"slots\"]\nlist:\n  - 1\n  - two\n---\n{% filter file(\"out.txt\") %}{{ config | tojson }}{% endfilter %}";
    let r = generate(&["M"], template);
    let config: serde_json::Value = serde_json::from_str(file(&r, "out.txt")).unwrap();
    assert_eq!(
        config,
        serde_json::json!({ "lang": "cpp", "guard": { "prefix": "a_." }, "keywords": ["signals", "slots"], "list": [1, "two"] })
    );
}

#[test]
fn guards_follow_the_language_and_keep_precedence() {
    let guards = |front_matter: &str, filter: &str| {
        let template = format!(
            "---\n{front_matter}\n---\n{{% filter file(\"g.txt\") %}}{{% for s in states %}}{{% for h in s.handlers %}}{{% for c in h.candidates %}}{{{{ c.guard | {filter} }}}}{{% endfor %}}{{% endfor %}}{{% endfor %}}{{% endfilter %}}"
        );
        file(&generate(&["G"], &template), "g.txt").to_string()
    };
    assert_eq!(guards("lang: cpp", "guard(prefix=\"a_.\")"), "a_.a() && !(a_.b() || a_.del())");
    assert_eq!(guards("lang: python", "guard"), "self.a() and not (self.b() or self.del_())");
    let none =
        generate(&["Empty"], "---\nlang: python\n---\n{% filter file(\"g.txt\") %}{{ none | guard }}{% endfilter %}");
    assert_eq!(file(&none, "g.txt"), "True");
}

#[test]
fn one_template_writes_many_files() {
    let template = "---\nlang: c\n---\n{% filter file(machine.name ~ \".h\") %}\n// {{ machine.name | upper_snake }}\n{% endfilter %}\n{% filter file(\"impl.c\") %}\n{% for s in states %}{{ s.name }};{% endfor %}\n{% endfilter %}\n";
    let r = generate(&["TrafficLight"], template);
    let files: Vec<(&str, &str)> = r.files.iter().map(|f| (f.path.as_str(), f.content.as_str())).collect();
    assert_eq!(files, [("TrafficLight.h", "// TRAFFIC_LIGHT\n"), ("impl.c", "Red;")]);
}

#[test]
fn warn_and_error_report_issues_and_errors_stop_the_generation() {
    let warned = generate(
        &["One"],
        "{% do warn(\"careful: \", machine.name, id=\"A\") %}{% filter file(\"a\") %}a{% endfilter %}",
    );
    assert_eq!(warned.exit_code, 0);
    let issues: Vec<(&str, &str, &str)> =
        warned.issues.iter().map(|i| (i.id.as_str(), i.severity, i.message.as_str())).collect();
    assert_eq!(issues, [("A", "warning", "careful: One")]);
    let failed = generate(&["One"], "{% do error(\"no\") %}{% filter file(\"a\") %}a{% endfilter %}");
    assert_eq!(failed.exit_code, 1);
    assert!(failed.files.is_empty());
    let issues: Vec<(&str, &str)> = failed.issues.iter().map(|i| (i.severity, i.message.as_str())).collect();
    assert_eq!(issues, [("error", "no")]);
}

#[test]
fn file_names_outside_the_output_folder_are_refused() {
    let report = |r: &Response| {
        let mut all: Vec<String> = r.issues.iter().map(|i| i.message.clone()).collect();
        all.extend(r.error.clone());
        all.join("\n")
    };
    let outside = generate(&["M"], "{% filter file(\"../x\") %}{% endfilter %}");
    assert_ne!(outside.exit_code, 0);
    assert!(report(&outside).contains("inside the output folder"), "{}", report(&outside));
    let none = generate(&["M"], "nothing");
    assert_ne!(none.exit_code, 0);
    assert!(report(&none).contains("declares no files"), "{}", report(&none));
}

#[test]
fn sml_shares_fsm_timers_h_and_passes_it_on_to_submachines_with_time_events() {
    let r = generate_sml(&["Keywords", "Composite", "Sub", "Host"]);
    assert_eq!(r.exit_code, 0, "{:?}", r.issues.iter().map(|i| &i.message).collect::<Vec<_>>());
    assert_eq!(r.files.iter().filter(|f| f.path == "FsmTimers.h").count(), 1);
    assert!(file(&r, "Keywords.h").contains("Keywords(KeywordsActions& actions, FsmTimers& timers);"));
    assert!(file(&r, "Composite.h").contains("explicit Composite(CompositeActions& actions);"));
    assert!(file(&r, "Host.h").contains("Host(HostActions& actions, FsmTimers& timers);"));
    assert!(!file(&r, "KeywordsActions.h").contains("Timer"));
}

#[test]
fn sml_warns_where_the_generated_code_works_around_boost_sml() {
    let r = generate_sml(&["Points", "Forks", "Local", "Nested"]);
    assert_eq!(
        messages(&r, "warning"),
        [
            "Entry point 'C.in': Boost.SML has no entry points; transitions to it enter the state, whose initial pseudostates follow the entry point",
            "Exit point 'C.out': Boost.SML has no exit points; the state taking the event leaves the composite state through an internal event",
            "Fork 'fork': Boost.SML has no forks; transitions to it enter the composite state, whose initial pseudostates lead to the fork's targets",
            "Join 'join': Boost.SML has no joins; the completion of each source checks that the others have completed, then the composite state is left through an internal event",
            "Transition 'C -> C2 (local)': Boost.SML has no local transitions; it is written as a transition of each state of C's region, which leaves the active substate but not C",
            "Transition 'C -> C1 (external)': Boost.SML has no transitions into a composite state's inside; it enters C, whose initial pseudostate leads on to C1",
            "Transition 'A -> Deep (dive)': Boost.SML has no transitions into a composite state's inside; it enters C, whose initial pseudostate leads on to D",
            "Transition 'Deep -> A (surface)': Boost.SML has no transitions out of a composite state's inside; Deep takes the event and C is left through an internal event",
            "Transition 'Deep -> C0 (up)': Boost.SML has no transitions out of a composite state's inside; Deep takes the event and D is left through an internal event",
        ]
    );
}

#[test]
fn sml_warns_about_each_transitions_own_way_not_about_default_entries_it_does_not_take() {
    // The machine's default entry goes through a fork; X -> A2 enters P's inside without it.
    assert_eq!(
        messages(&generate_sml(&["ForkInitDive"]), "warning"),
        [
            "Transition 'initial transition of Root': Boost.SML has no transitions into a composite state's inside; it enters P, whose initial pseudostate leads on to A2",
            "Transition 'X -> A2 (dive)': Boost.SML has no transitions into a composite state's inside; it enters P, whose initial pseudostate leads on to A2",
        ]
    );
}

#[test]
fn sml_warns_about_a_ways_into_a_composite_states_inside_when_another_way_goes_through_a_fork() {
    // S -e-> p, a junction or a choice: [deep()] to fork f into A2 and B1, [else] to A2.
    for machine in ["WaysJunction", "WaysChoice"] {
        assert_eq!(
            messages(&generate_sml(&[machine]), "warning"),
            [
                "Fork 'f': Boost.SML has no forks; transitions to it enter the composite state, whose initial pseudostates lead to the fork's targets",
                "Transition 'S -> p (e)': Boost.SML has no transitions into a composite state's inside; it enters P, whose initial pseudostate leads on to A2",
            ],
            "{machine}"
        );
    }
}

#[test]
fn sml_warns_about_every_transition_sharing_a_route_not_only_the_first() {
    // A and B both enter C at choice ch, whose else branch leaves C.
    assert_eq!(
        messages(&generate_sml(&["RouteShare"]), "warning"),
        [
            "Transition 'A -> ch (e1)': Boost.SML has no transitions out of a composite state's inside; a choice takes the event and C is left through an internal event",
            "Transition 'A -> ch (e1)': Boost.SML has no transitions into a composite state's inside; it enters C, whose initial pseudostate leads on to a choice",
            "Transition 'B -> ch (e2)': Boost.SML has no transitions out of a composite state's inside; a choice takes the event and C is left through an internal event",
            "Transition 'B -> ch (e2)': Boost.SML has no transitions into a composite state's inside; it enters C, whose initial pseudostate leads on to a choice",
        ]
    );
}

#[test]
fn sml_warns_about_a_regions_default_entry_on_its_initial_transition_not_on_the_entry_points_routing_through_it() {
    // The machine's entry points in1 and in2 go to C's entry point cin, which enters C's second region at Y1 with an
    // effect; C's first region then takes its default entry after that effect, straight to D2 inside D. Y1 is also
    // where the second region's initial pseudostate leads, but entering it from cin isn't taking that initial
    // transition: a route of its own, which each entry point is warned about.
    assert_eq!(
        messages(&generate_sml(&["EntryPointsShare"]), "warning"),
        [
            "Transition 'initial transition of C_region1': Boost.SML has no transitions into a composite state's inside; it enters D, whose initial pseudostate leads on to D2",
            "Transition 'entry point in1': Boost.SML has no transitions into a composite state's inside; it enters C, whose initial pseudostate leads on to Y1",
            "Transition 'entry point in2': Boost.SML has no transitions into a composite state's inside; it enters C, whose initial pseudostate leads on to Y1",
        ]
    );
}

#[test]
fn sml_does_not_warn_when_orthogonal_regions_react_to_the_same_event_with_guards() {
    // The guards are evaluated first.
    assert!(messages(&generate_sml(&["Ortho"]), "warning").is_empty());
}

#[test]
fn sml_refuses_what_boost_sml_cannot_run_and_names_that_would_not_compile() {
    let r = generate_sml(&["Bad"]);
    assert_ne!(r.exit_code, 0);
    assert_eq!(
        messages(&r, "error"),
        [
            "Event 'offer': its method offer() clashes with a method of the generated class Bad; rename the event",
            "'go' is called both as a behavior and as a condition: in C++ it would be two methods go() returning void and bool; rename one of them",
            "Transition 'P -> P (reset)': Boost.SML has no local transitions, and this one would leave several regions of P together, or is a completion transition along with one that leaves P",
            "Transition 'P -> X': Boost.SML has no local transitions, and this one would leave several regions of P together, or is a completion transition along with one that leaves P",
        ]
    );
}
