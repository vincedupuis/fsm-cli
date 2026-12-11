//! Every machine the validator accepts gets a code model: `tests/combinations/Base.fsm`, which holds every kind of
//! vertex, at the top level, inside states and on their borders, with one or two transitions more, of every kind,
//! between all its vertices. The machines the validator accepts must build their code model without panicking, and
//! the machines it refuses must be refused by a rule with its own message, never by the general error of a route that
//! can't be worked out (`UNROUTED`).

use std::cell::Cell;
use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::Once;

use crate::codemodel::{Options, to_code_model};
use crate::format::read_machine;
use crate::generate::machine_points;
use crate::model::ModelIndex;
use crate::model::{
    FsmModel, SubmachineInfo, Transition, TransitionKind, VertexType, has_default_entry, machine_connection_points,
};
use crate::validation::{UNROUTED, allows_else, at_once, validate};

const BASE: &str = include_str!("../tests/combinations/Base.fsm");
const SUB: &str = include_str!("../tests/combinations/Sub.fsm");

fn read(text: &str) -> FsmModel {
    read_machine(text).unwrap_or_else(|_| panic!("the test machines read")).model
}

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// `f`, or the message of its panic, which isn't printed.
fn quietly<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !QUIET.get() {
                previous(info)
            }
        }));
    });
    QUIET.set(true);
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    QUIET.set(false);
    result.map_err(|e| {
        e.downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| e.downcast_ref::<String>().cloned())
            .unwrap_or_default()
    })
}

/// The machines of the test: Base.fsm and what it uses.
struct Machines {
    base: FsmModel,
    info: HashMap<String, SubmachineInfo>,
    options: Options,
}

impl Machines {
    fn new() -> Machines {
        let sub = read(SUB);
        let sub_checked = validate(&sub, &HashMap::new()).checked.expect("Sub.fsm is valid");
        let mut sub_code = to_code_model(&sub_checked, &Options::default());
        sub_code.point_ids = machine_points(&sub);
        let info = HashMap::from([(
            "Sub.fsm".to_string(),
            SubmachineInfo {
                found: true,
                name: sub.name().to_string(),
                points: machine_connection_points(&sub),
                default_entry: has_default_entry(&sub),
                at_once: at_once(&sub, &HashMap::new()),
                recursive: false,
            },
        )]);
        let submachines = HashMap::from([("Sub.fsm".to_string(), Rc::new(sub_code))]);
        let base = read(BASE);
        assert!(validate(&base, &info).checked.is_some(), "Base.fsm is valid");
        Machines { base, info, options: Options { submachines, ..Default::default() } }
    }

    /// Base.fsm with `added`: None when a rule refuses it, else the panic building its code model, if any, or the
    /// general error a missing rule lets through (`UNROUTED`).
    fn build(&self, added: &[Transition]) -> Option<Result<(), String>> {
        let mut m = self.base.clone();
        m.transitions.extend(added.iter().cloned());
        let validation = validate(&m, &self.info);
        if validation.issues.iter().any(|i| i.message == UNROUTED) {
            return Some(Err(format!("no rule refuses it: \"{UNROUTED}\"")));
        }
        let checked = validation.checked?;
        Some(quietly(|| to_code_model(&checked, &self.options)).map(|_| ()))
    }
}

/// A transition from `s` to `g`, triggered when `s` is a state, guarded when `s` takes `else`.
fn transition(m: &FsmModel, n: usize, s: usize, g: usize, kind: TransitionKind, trigger: bool) -> Transition {
    let ix = ModelIndex::new(m);
    let mut t = Transition::new(&format!("added{n}"), &m.vertices[s].id, &m.vertices[g].id, kind);
    if trigger {
        t.triggers = vec!["z".to_string()];
    }
    if allows_else(&ix, s) {
        t.guard = "g()".to_string();
    }
    t
}

fn describe(m: &FsmModel, added: &[Transition]) -> String {
    let _ = m;
    added
        .iter()
        .map(|t| {
            let on = if t.triggers.is_empty() { String::new() } else { " on z".to_string() };
            format!("{} -> {} ({:?}{on})", t.source, t.target, t.kind)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The vertices of Base.fsm, comments aside.
fn vertices(m: &FsmModel) -> Vec<usize> {
    (0..m.vertices.len()).filter(|&v| m.vertices[v].vtype != VertexType::Comment).collect()
}

/// Runs `cases` (each giving the transitions to add) on every core: the accepted machines and the failures.
fn run(cases: Vec<Vec<(usize, usize, TransitionKind, bool)>>) -> (usize, usize, Vec<String>) {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = cases.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = cases
            .chunks(chunk)
            .map(|cases| {
                scope.spawn(move || {
                    let machines = Machines::new();
                    let m = &machines.base;
                    let (mut accepted, mut failures) = (0, Vec::new());
                    for case in cases {
                        let added: Vec<Transition> = case
                            .iter()
                            .enumerate()
                            .map(|(n, &(s, g, kind, trigger))| transition(m, n, s, g, kind, trigger))
                            .collect();
                        match machines.build(&added) {
                            None => {}
                            Some(Ok(())) => accepted += 1,
                            Some(Err(message)) => {
                                accepted += 1;
                                failures.push(format!("{}: {message}", describe(m, &added)));
                            }
                        }
                    }
                    (accepted, failures)
                })
            })
            .collect();
        let mut out = (cases.len(), 0, Vec::new());
        for h in handles {
            let (accepted, failures) = h.join().unwrap();
            out.1 += accepted;
            out.2.extend(failures);
        }
        out
    })
}

fn check(what: &str, cases: Vec<Vec<(usize, usize, TransitionKind, bool)>>) {
    let (tried, accepted, failures) = run(cases);
    eprintln!("{what}: {tried} machines tried, {accepted} accepted");
    assert!(failures.is_empty(), "{} accepted machines fail:\n{}", failures.len(), failures.join("\n"));
}

const KINDS: [TransitionKind; 2] = [TransitionKind::External, TransitionKind::Local];

fn is_state(m: &FsmModel, v: usize) -> bool {
    m.vertices[v].vtype == VertexType::State
}

/// One transition more: from every vertex to every vertex, of every kind, with and without a trigger from a state.
#[test]
fn one_transition_more() {
    let m = read(BASE);
    let mut cases = Vec::new();
    for s in vertices(&m) {
        let triggers: &[bool] = if is_state(&m, s) { &[false, true] } else { &[false] };
        for &trigger in triggers {
            cases.push(vec![(s, s, TransitionKind::Internal, trigger)]);
            for g in vertices(&m) {
                for kind in KINDS {
                    cases.push(vec![(s, g, kind, trigger)]);
                }
            }
        }
    }
    check("one transition more", cases);
}

/// Two transitions more, through a pseudostate: into it from every vertex and out of it to every vertex, of every
/// kind; and two out of it.
#[test]
fn two_transitions_more() {
    let m = read(BASE);
    let all = vertices(&m);
    let pseudostates: Vec<usize> = all
        .iter()
        .copied()
        .filter(|&p| m.vertices[p].vtype != VertexType::State && m.vertices[p].vtype != VertexType::Final)
        .collect();
    let mut cases = Vec::new();
    for &p in &pseudostates {
        for &s in &all {
            for &g in &all {
                for k1 in KINDS {
                    for k2 in KINDS {
                        cases.push(vec![(s, p, k1, is_state(&m, s)), (p, g, k2, false)]);
                    }
                }
            }
        }
        for (i, &g1) in all.iter().enumerate() {
            for &g2 in &all[i..] {
                for k1 in KINDS {
                    for k2 in KINDS {
                        cases.push(vec![(p, g1, k1, false), (p, g2, k2, false)]);
                    }
                }
            }
        }
    }
    check("two transitions more", cases);
}
