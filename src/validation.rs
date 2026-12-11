//! UML 2.5.1 well-formedness rules, the text grammar and reachability.

use std::collections::{HashMap, HashSet};

use crate::checked::{Checked, CheckedTransition, CheckedVertex, Route, Router};
use crate::expressions::{self as expr, Condition};
use crate::model::{
    AtOnce, FsmModel, MachineAtOnce, MachineKind, ModelIndex, PointKind, SubmachineInfo, Transition, TransitionKind,
    VertexType, js_space, js_trim, unresolved,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Issue {
    /// Id of the offending vertex or transition ('' for the machine itself).
    pub id: String,
    pub severity: Severity,
    pub message: String,
}

fn type_label(t: VertexType) -> &'static str {
    match t {
        VertexType::State => "state",
        VertexType::Final => "final state",
        VertexType::Initial => "initial pseudostate",
        VertexType::ShallowHistory => "shallow history",
        VertexType::DeepHistory => "deep history",
        VertexType::Choice => "choice",
        VertexType::Junction => "junction",
        VertexType::Fork => "fork",
        VertexType::Join => "join",
        VertexType::EntryPoint => "entry point",
        VertexType::ExitPoint => "exit point",
        VertexType::ConnectionPointRef => "connection point reference",
        VertexType::Terminate => "terminate",
        VertexType::Comment => "comment",
    }
}

/// The result of `validate`.
pub struct Validation {
    pub issues: Vec<Issue>,
    /// The machine, checked: None when it has errors.
    pub checked: Option<Checked>,
}

struct Checker<'a> {
    model: &'a FsmModel,
    ix: ModelIndex<'a>,
    submachines: &'a HashMap<String, SubmachineInfo>,
    issues: Vec<Issue>,
    /// The texts `check_text` parsed.
    texts: Texts,
}

/// The texts of the machine, as `check_text` parsed them: empty where a text breaks the grammar (an error then).
#[derive(Default)]
struct Texts {
    vertices: Vec<VertexTexts>,
    transitions: Vec<TransitionTexts>,
}

/// A state's behaviors and invariant.
#[derive(Default, Clone)]
struct VertexTexts {
    entry: Vec<String>,
    exit: Vec<String>,
    activities: Vec<String>,
    invariant: Option<Condition>,
}

/// A transition's guard and precondition (None for `else`), postcondition and effect.
#[derive(Default, Clone)]
struct TransitionTexts {
    guard: Option<Condition>,
    precondition: Option<Condition>,
    postcondition: Option<Condition>,
    action: Vec<String>,
}

impl Checker<'_> {
    fn add(&mut self, id: &str, severity: Severity, message: String) {
        self.issues.push(Issue { id: id.to_string(), severity, message });
    }

    fn name(&self, v: Option<usize>) -> String {
        match v {
            None => "?".to_string(),
            Some(v) => {
                let v = self.ix.v(v);
                if v.name.is_empty() { type_label(v.vtype).to_string() } else { format!("'{}'", v.name) }
            }
        }
    }

    fn machine_name(&self, href: &str) -> String {
        match self.submachines.get(href).map(|s| s.name.as_str()) {
            Some(n) if !n.is_empty() => format!("'{n}'"),
            _ => format!("'{href}'"),
        }
    }
}

/// The error on a transition whose route can't be worked out (`checked`). Only a missing rule lets one through: every
/// case reaching it should get a rule with its own message first (`src/combinations.rs` checks it).
pub(crate) const UNROUTED: &str = "fsm can't work out which states taking this transition exits and enters.";

/// Checks the UML 2.5.1 well-formedness rules that apply to state machines, and gives the machine checked when it has
/// no errors. `submachines` describes the machines referenced by submachine states, when known.
pub fn validate(model: &FsmModel, submachines: &HashMap<String, SubmachineInfo>) -> Validation {
    let texts = Texts {
        vertices: vec![VertexTexts::default(); model.vertices.len()],
        transitions: vec![TransitionTexts::default(); model.transitions.len()],
    };
    let mut c = Checker { model, ix: ModelIndex::new(model), submachines, issues: Vec::new(), texts };
    let protocol = model.kind == MachineKind::Protocol;
    use Severity::*;

    let all_regions: Vec<_> =
        model.regions.iter().chain(model.vertices.iter().flat_map(|v| v.regions.iter())).collect();
    check_names(&mut c);

    // Containment
    for (vi, v) in model.vertices.iter().enumerate() {
        match v.vtype {
            VertexType::EntryPoint | VertexType::ExitPoint => {
                // Either on the border of a state, or a connection point of the machine itself (top-level region).
                let owner = c.ix.vertex(&v.parent);
                let machine_level = model.regions.iter().any(|r| r.id == v.parent);
                if machine_level {
                    // The machine's own connection point.
                } else if owner.is_none_or(|o| c.ix.v(o).vtype != VertexType::State) {
                    let msg = format!(
                        "{}: entry and exit points belong on the border of a state or at the top level of the state machine.",
                        c.name(Some(vi))
                    );
                    c.add(&v.id, Error, msg);
                } else if let Some(sub) = &c.ix.v(owner.unwrap()).submachine {
                    let msg = format!(
                        "A submachine state cannot own entry/exit points; use a connection point reference to a point of {} instead.",
                        c.machine_name(sub)
                    );
                    c.add(&v.id, Error, msg);
                } else if c.ix.v(owner.unwrap()).regions.is_empty() {
                    let msg =
                        format!("Only composite states can have entry/exit points; add a region to {}.", c.name(owner));
                    c.add(&v.id, Error, msg);
                }
            }
            VertexType::ConnectionPointRef => {
                let owner = c.ix.vertex(&v.parent).map(|o| c.ix.v(o));
                if owner.is_none_or(|o| o.vtype != VertexType::State || o.submachine.is_none()) {
                    c.add(
                        &v.id,
                        Error,
                        "A connection point reference must be placed on the border of a submachine state.".into(),
                    );
                }
            }
            _ => {
                if c.ix.region_owner(&v.parent).is_none() {
                    let msg = format!("{} is not contained in a known region.", c.name(Some(vi)));
                    c.add(&v.id, Error, msg);
                }
            }
        }
    }

    // Regions
    if let Some(second) = model.regions.get(1) {
        c.add(&second.id, Error, "A state machine has one region: put several in a composite state.".into());
    }
    for r in all_regions {
        let kids: Vec<&crate::model::Vertex> = c.ix.children_of(&r.id).into_iter().map(|k| c.ix.v(k)).collect();
        let count = |t: VertexType| kids.iter().filter(|k| k.vtype == t).map(|k| k.id.as_str()).collect::<Vec<_>>();
        let owner = c.ix.region_owner(&r.id).flatten();
        let where_ = match owner {
            Some(_) => format!("region of {}", c.name(owner)),
            None => "top-level region".to_string(),
        };
        for (t, label) in [
            (VertexType::Initial, "initial pseudostate"),
            (VertexType::ShallowHistory, "shallow history"),
            (VertexType::DeepHistory, "deep history"),
        ] {
            for id in count(t).into_iter().skip(1) {
                c.add(id, Error, format!("A {where_} can contain at most one {label}."));
            }
        }
        let histories: Vec<&str> = kids
            .iter()
            .filter(|k| matches!(k.vtype, VertexType::ShallowHistory | VertexType::DeepHistory))
            .map(|k| k.id.as_str())
            .collect();
        if !histories.is_empty() && owner.is_none() {
            for id in histories {
                c.add(id, Error, "A history pseudostate can only be inside a composite state.".into());
            }
        }
    }

    let after_left = reached_after_leaving(&c);

    // Vertices
    for (vi, v) in model.vertices.iter().enumerate() {
        let out: Vec<_> = c.ix.outgoing(&v.id).into_iter().filter(|t| t.kind != TransitionKind::Internal).collect();
        let inc: Vec<_> = c.ix.incoming(&v.id).into_iter().filter(|t| t.kind != TransitionKind::Internal).collect();
        match v.vtype {
            VertexType::Initial => {
                if out.is_empty() || (out.len() == 1 && unresolved(&out[0].target) == Some("")) {
                    c.add(&v.id, Error, "The initial pseudostate has no target.".into());
                } else if out.len() != 1 {
                    c.add(&v.id, Error, "An initial pseudostate must have exactly one outgoing transition.".into());
                }
                if !inc.is_empty() {
                    c.add(&v.id, Error, "An initial pseudostate cannot have incoming transitions.".into());
                }
                for t in &out {
                    if !t.guard.is_empty() {
                        c.add(
                            &t.id,
                            Error,
                            "The transition leaving an initial pseudostate cannot have a guard.".into(),
                        );
                    }
                    // It starts its region (UML 14.2.3.7): leaving it, the region would start again and again.
                    if !ends_inside(&c.ix, t, &v.parent) {
                        let msg = "The transition leaving an initial pseudostate must end inside its region.";
                        c.add(&t.id, Error, msg.into());
                    }
                }
            }
            VertexType::Final => {
                if !out.is_empty() {
                    c.add(&v.id, Error, "A final state cannot have outgoing transitions.".into());
                }
                if !v.regions.is_empty() || !v.entry.is_empty() || !v.exit.is_empty() || !v.do_activity.is_empty() {
                    c.add(&v.id, Error, "A final state cannot have regions or entry/exit/do behaviors.".into());
                }
            }
            VertexType::Terminate => {
                if !out.is_empty() {
                    c.add(&v.id, Error, "A terminate pseudostate cannot have outgoing transitions.".into());
                }
            }
            VertexType::ShallowHistory | VertexType::DeepHistory => {
                if protocol {
                    c.add(&v.id, Error, "A protocol state machine cannot have history pseudostates.".into());
                }
                if out.len() > 1 {
                    c.add(
                        &v.id,
                        Error,
                        "A history pseudostate can have at most one outgoing (default) transition.".into(),
                    );
                }
                // Its default transition goes to a vertex of its region (UML 14.2.3.4.4).
                for t in &out {
                    if !ends_inside(&c.ix, t, &v.parent) {
                        let msg = "The default transition of a history pseudostate must end inside its region.";
                        c.add(&t.id, Error, msg.into());
                    }
                }
            }
            VertexType::Fork => {
                if inc.len() != 1 {
                    c.add(&v.id, Error, "A fork must have exactly one incoming transition.".into());
                }
                if out.len() < 2 {
                    c.add(&v.id, Error, "A fork must have at least two outgoing transitions.".into());
                }
                for t in &out {
                    // A protocol transition's precondition is its guard.
                    if !t.guard.is_empty() || !t.triggers.is_empty() || (protocol && !t.precondition.is_empty()) {
                        let what = if protocol { "preconditions" } else { "guards" };
                        c.add(&t.id, Error, format!("Transitions leaving a fork cannot have {what} or triggers."));
                    }
                    if let Some(g) = c.ix.vertex(&t.target)
                        && !matches!(c.ix.v(g).vtype, VertexType::State | VertexType::Final)
                    {
                        c.add(&t.id, Error, "Transitions leaving a fork must target a state.".into());
                    }
                }
                let targets: Vec<usize> = out.iter().filter_map(|t| c.ix.vertex(&t.target)).collect();
                if !pairwise_orthogonal(&c, &targets) {
                    c.add(&v.id, Error, "The targets of a fork must be in different orthogonal regions.".into());
                }
            }
            VertexType::Join => {
                if out.len() != 1 {
                    c.add(&v.id, Error, "A join must have exactly one outgoing transition.".into());
                }
                if inc.len() < 2 {
                    c.add(&v.id, Error, "A join must have at least two incoming transitions.".into());
                }
                for t in &inc {
                    if !t.guard.is_empty() || !t.triggers.is_empty() || (protocol && !t.precondition.is_empty()) {
                        let what = if protocol { "preconditions" } else { "guards" };
                        c.add(&t.id, Error, format!("Transitions entering a join cannot have {what} or triggers."));
                    }
                    if let Some(s) = c.ix.vertex(&t.source)
                        && c.ix.v(s).vtype != VertexType::State
                    {
                        c.add(&t.id, Error, "Transitions entering a join must come from a state.".into());
                    }
                }
                let sources: Vec<usize> = inc.iter().filter_map(|t| c.ix.vertex(&t.source)).collect();
                if !pairwise_orthogonal(&c, &sources) {
                    c.add(&v.id, Error, "The sources of a join must be in different orthogonal regions.".into());
                }
            }
            VertexType::Choice | VertexType::Junction => {
                let kind = v.vtype.as_str();
                if inc.is_empty() {
                    c.add(&v.id, Error, format!("A {kind} must have at least one incoming transition."));
                }
                if out.is_empty() {
                    c.add(&v.id, Error, format!("A {kind} must have at least one outgoing transition."));
                }
                branch_rules(&mut c, &out, kind, protocol);
                // A choice is reached after its source was left: with no branch to take, the machine would be stuck.
                if v.vtype == VertexType::Choice {
                    let what = if protocol { "precondition" } else { "guard" };
                    needs_else(
                        &mut c,
                        &v.id,
                        &out,
                        format!("A choice needs an [else] branch, taken when no other {what} holds."),
                    );
                } else if let Some(origin) = after_left.get(v.id.as_str()) {
                    let what = if protocol { "precondition" } else { "guard" };
                    let msg = format!(
                        "A junction reached after {origin} needs an [else] branch, taken when no other {what} holds."
                    );
                    needs_else(&mut c, &v.id, &out, msg);
                }
            }
            VertexType::EntryPoint => {
                let owner = c.ix.vertex(&v.parent);
                // Every transition leaving an entry point is taken, as a fork's are.
                for t in &out {
                    if !t.guard.is_empty() || (protocol && !t.precondition.is_empty()) {
                        let what = if protocol { "preconditions" } else { "guards" };
                        c.add(&t.id, Error, format!("Transitions leaving an entry point cannot have {what}."));
                    }
                }
                // At most one transition into each region of its state (of the machine, for the machine's own).
                let mut regions = HashSet::new();
                for t in &out {
                    let Some(target) = c.ix.vertex(&t.target) else { continue };
                    if let Some(r) = c.ix.region_within(target, owner)
                        && !regions.insert(r)
                    {
                        let msg = format!(
                            "Entry point {} can have at most one transition into each region.",
                            c.name(Some(vi))
                        );
                        c.add(&t.id, Error, msg);
                    }
                }
                if owner.is_none() && out.is_empty() {
                    let msg =
                        format!("Entry point {} of the state machine has no outgoing transition.", c.name(Some(vi)));
                    c.add(&v.id, Error, msg);
                }
                if owner.is_none() {
                    for t in &inc {
                        let msg = format!(
                            "Entry point {} of the state machine cannot have incoming transitions; it is entered from a referencing submachine state's connection point reference.",
                            c.name(Some(vi))
                        );
                        c.add(&t.id, Error, msg);
                    }
                }
                // Inside: in one of its regions, not on its border (an "internal Vertex", 14.2.3.4.6); or, drawn inside
                // as UML's figure of local transitions has them (14.2.4.9), its state's own border (its regions start
                // by default) or one of its exit points (the state is left at once), which is then its only transition.
                if let Some(o) = owner {
                    let oid = c.ix.v(o).id.clone();
                    let own_exit: Vec<bool> = out
                        .iter()
                        .map(|t| {
                            c.ix.vertex(&t.target)
                                .is_some_and(|g| c.ix.v(g).vtype == VertexType::ExitPoint && c.ix.v(g).parent == oid)
                        })
                        .collect();
                    if out.len() > 1
                        && let Some(i) = own_exit.iter().position(|&x| x)
                    {
                        let msg = format!(
                            "Entry point {} leads to an exit point of {}, which leaves it at once: it can have no other transition.",
                            c.name(Some(vi)),
                            c.name(Some(o))
                        );
                        c.add(&out[i].id, Error, msg);
                    }
                    for (t, own_exit) in out.iter().zip(own_exit) {
                        if let Some(target) = c.ix.vertex(&t.target)
                            && target != o
                            && !own_exit
                            && c.ix.region_within(target, Some(o)).is_none()
                        {
                            let msg = format!(
                                "Transitions leaving entry point {} must target a vertex inside {}.",
                                c.name(Some(vi)),
                                c.name(Some(o))
                            );
                            c.add(&t.id, Error, msg);
                        }
                    }
                }
            }
            VertexType::ExitPoint => {
                let owner = c.ix.vertex(&v.parent);
                // Its owner is left through it (UML 14.2.3.4.6): from inside (its points included) or from the owner
                // itself. From outside, the owner may not be active.
                if let Some(o) = owner {
                    let oid = &c.ix.v(o).id;
                    for t in &inc {
                        let Some(s) = c.ix.vertex(&t.source) else { continue };
                        if s != o && !c.ix.is_inside(s, oid) {
                            let msg = format!(
                                "Transitions entering exit point {} must come from inside {}.",
                                c.name(Some(vi)),
                                c.name(Some(o))
                            );
                            c.add(&t.id, Error, msg);
                        }
                    }
                }
                if owner.is_none() && !out.is_empty() {
                    for t in &out {
                        let msg = format!(
                            "Exit point {} of the state machine cannot have outgoing transitions; the referencing submachine state continues from its connection point reference.",
                            c.name(Some(vi))
                        );
                        c.add(&t.id, Error, msg);
                    }
                }
                if let Some(o) = owner
                    && !inc.is_empty()
                    && out.is_empty()
                {
                    let msg = format!(
                        "Exit point {} has no outgoing transition: leaving {} through it would enter no state.",
                        c.name(Some(vi)),
                        c.name(Some(o))
                    );
                    c.add(&v.id, Error, msg);
                }
                if owner.is_some() {
                    branch_rules(&mut c, &out, "exit point", protocol);
                    if let Some(origin) = after_left.get(v.id.as_str()) {
                        let what = if protocol { "precondition" } else { "guard" };
                        let msg = format!(
                            "Exit point {} is reached after {origin}: it needs an [else] branch, taken when no other {what} holds.",
                            c.name(Some(vi))
                        );
                        needs_else(&mut c, &v.id, &out, msg);
                    }
                }
                if let Some(o) = owner {
                    for t in &out {
                        if let Some(target) = c.ix.vertex(&t.target) {
                            let oid = &c.ix.v(o).id;
                            // Back into the state, as an external self-transition may (14.2.4.9): the state itself
                            // or one of its entry points.
                            let gv = c.ix.v(target);
                            let back = gv.id == *oid || (gv.vtype == VertexType::EntryPoint && gv.parent == *oid);
                            if !back && c.ix.is_inside(target, oid) {
                                let msg = format!(
                                    "Transitions leaving exit point {} must target a vertex outside {}, {} itself or one of its entry points.",
                                    c.name(Some(vi)),
                                    c.name(Some(o)),
                                    c.name(Some(o))
                                );
                                c.add(&t.id, Error, msg);
                            }
                        }
                    }
                }
            }
            VertexType::ConnectionPointRef => {
                let owner = c.ix.vertex(&v.parent);
                let kind = v.point_kind;
                let owner_sub = owner.and_then(|o| c.ix.v(o).submachine.clone());
                let info = owner_sub.as_ref().and_then(|s| c.submachines.get(s));
                let target = info.filter(|i| i.found).and_then(|i| i.points.iter().find(|p| p.id == v.point_ref));
                let label = match target {
                    Some(t) if !t.name.is_empty() => format!("'{}'", t.name),
                    _ => "connection point reference".to_string(),
                };
                if v.point_ref.is_empty() {
                    c.add(
                        &v.id,
                        Error,
                        "The connection point reference does not refer to an entry or exit point of the submachine."
                            .into(),
                    );
                } else if let (Some(sub), Some(true)) = (&owner_sub, info.map(|i| i.found)) {
                    match target {
                        None => {
                            let msg =
                                format!("{} has no entry or exit point named '{}'.", c.machine_name(sub), v.point_ref);
                            c.add(&v.id, Error, msg);
                        }
                        Some(t) if t.kind != kind => {
                            let msg = format!(
                                "{label} is an {} point of {}, but it is referenced as an {} point.",
                                t.kind.as_str(),
                                c.machine_name(sub),
                                kind.as_str()
                            );
                            c.add(&v.id, Error, msg);
                        }
                        _ => {}
                    }
                }
                if kind == PointKind::Entry {
                    if !out.is_empty() {
                        c.add(&v.id, Error, format!("Entry reference {label} cannot have outgoing transitions; execution continues at the entry point inside the submachine."));
                    }
                    for t in &inc {
                        if let (Some(src), Some(o)) = (c.ix.vertex(&t.source), owner) {
                            let oid = &c.ix.v(o).id;
                            // Back into the state, as an external self-transition may (14.2.4.9): from the state
                            // itself or one of its exit references.
                            let sv = c.ix.v(src);
                            let back = sv.id == *oid
                                || (sv.vtype == VertexType::ConnectionPointRef
                                    && sv.point_kind == PointKind::Exit
                                    && sv.parent == *oid);
                            if !back && c.ix.is_inside(src, oid) {
                                let msg = format!(
                                    "Transitions into entry reference {label} must come from outside {}, from {} itself or from one of its exit references.",
                                    c.name(Some(o)),
                                    c.name(Some(o))
                                );
                                c.add(&t.id, Error, msg);
                            }
                        }
                    }
                } else {
                    if !inc.is_empty() {
                        c.add(&v.id, Error, format!("Exit reference {label} cannot have incoming transitions; it is reached when the submachine leaves through its exit point."));
                    }
                    if out.is_empty() {
                        c.add(&v.id, Error, format!("Exit reference {label} has no outgoing transition."));
                    }
                    // Its transitions are taken after the submachine has left: none to take would leave the machine stuck.
                    branch_rules(&mut c, &out, "exit reference", protocol);
                    let what = if protocol { "precondition" } else { "guard" };
                    let msg = format!(
                        "Exit reference {label} is taken after the submachine has left: it needs an [else] branch, taken when no other {what} holds."
                    );
                    needs_else(&mut c, &v.id, &out, msg);
                }
                if let Some(o) = owner {
                    let oid = &c.ix.v(o).id;
                    let dup = model.vertices.iter().position(|x| {
                        !std::ptr::eq(x, v)
                            && x.vtype == VertexType::ConnectionPointRef
                            && x.parent == *oid
                            && !x.point_ref.is_empty()
                            && x.point_ref == v.point_ref
                    });
                    if dup.is_some_and(|d| d < vi) {
                        let msg = format!("{} already references {label}.", c.name(Some(o)));
                        c.add(&v.id, Error, msg);
                    }
                }
            }
            VertexType::State => {
                if let Some(sub) = &v.submachine {
                    if c.submachines.get(sub).is_some_and(|i| !i.found) {
                        c.add(&v.id, Error, format!("The referenced state machine '{sub}' was not found."));
                    }
                    if c.submachines.get(sub).is_some_and(|i| i.found && i.recursive) {
                        let msg = format!(
                            "Submachine state {} uses '{sub}', which uses this machine again (directly or through other machines): a machine can't contain itself.",
                            c.name(Some(vi))
                        );
                        c.add(&v.id, Error, msg);
                    }
                    if !v.regions.is_empty() {
                        let msg = format!("Submachine state {} cannot also own regions.", c.name(Some(vi)));
                        c.add(&v.id, Error, msg);
                    }
                    // Leaving through an exit point the state doesn't reference would leave it active with nothing
                    // running in it. A reference of the wrong kind has its own error.
                    if let Some(info) = c.submachines.get(sub).filter(|i| i.found) {
                        let refs: Vec<&str> =
                            c.ix.connection_points(vi)
                                .into_iter()
                                .map(|r| c.ix.v(r))
                                .filter(|r| r.vtype == VertexType::ConnectionPointRef)
                                .map(|r| r.point_ref.as_str())
                                .collect();
                        for p in info.points.iter().filter(|p| p.kind == PointKind::Exit) {
                            if !refs.contains(&p.id.as_str()) {
                                let msg = format!(
                                    "Submachine state {} has no exit reference for '{}' of {}: the submachine leaving through it would leave {} with nothing active.",
                                    c.name(Some(vi)),
                                    p.name,
                                    c.machine_name(sub),
                                    c.name(Some(vi))
                                );
                                c.add(&v.id, Error, msg);
                            }
                        }
                    }
                }
                if protocol && (!v.entry.is_empty() || !v.exit.is_empty() || !v.do_activity.is_empty()) {
                    let msg = format!(
                        "States of a protocol state machine cannot have entry/exit/do behaviors ({}).",
                        c.name(Some(vi))
                    );
                    c.add(&v.id, Error, msg);
                }
            }
            VertexType::Comment => {}
        }
    }

    // Transitions
    for t in &model.transitions {
        let s = c.ix.vertex(&t.source);
        let g = c.ix.vertex(&t.target);
        if s.is_none() {
            c.add(&t.id, Error, format!("Transition source '{}' does not exist.", t.source));
        }
        if g.is_none() {
            match unresolved(&t.target) {
                // An initial without target, reported on the initial pseudostate.
                Some("") if s.is_some_and(|s| c.ix.v(s).vtype == VertexType::Initial) => {}
                Some("") => {
                    c.add(&t.id, Error, "The default transition of a history pseudostate has no target.".into())
                }
                Some(r) => c.add(&t.id, Error, format!("Transition target '{r}' does not exist.")),
                None => c.add(&t.id, Error, format!("Transition target '{}' does not exist.", t.target)),
            }
        }
        let (Some(s), Some(g)) = (s, g) else { continue };
        let (sv, gv) = (c.ix.v(s), c.ix.v(g));
        if sv.vtype == VertexType::Comment || gv.vtype == VertexType::Comment {
            c.add(&t.id, Error, "Comments cannot be connected by transitions.".into());
            continue;
        }
        if (sv.vtype.is_pseudostate() || sv.vtype == VertexType::ConnectionPointRef) && !t.triggers.is_empty() {
            let msg = format!("Transitions leaving a pseudostate cannot have triggers (from {}).", c.name(Some(s)));
            c.add(&t.id, Error, msg);
        }
        if t.kind == TransitionKind::Internal && (s != g || sv.vtype != VertexType::State) {
            c.add(&t.id, Error, "An internal transition must start and end on the same state.".into());
        }
        // UML's state_is_external: a transition leaving an entry point stays inside its state (or machine).
        if sv.vtype == VertexType::EntryPoint && t.kind == TransitionKind::External {
            c.add(&t.id, Error, "Transitions leaving an entry point must be local.".into());
        }
        if t.kind == TransitionKind::Local {
            let composite = sv.vtype == VertexType::State && !sv.regions.is_empty();
            let container = if sv.vtype == VertexType::EntryPoint { &sv.parent } else { &sv.id };
            // On its border, the state's own entry points aren't inside it: a local transition ends on the border (the
            // state itself, as UML's figure of local transitions draws it, 14.2.4.9), an exit point or a vertex inside.
            let own_entry_point = gv.vtype == VertexType::EntryPoint && gv.parent == sv.id;
            // An entry point's targets are checked with the entry point (inside its state; anywhere in the machine).
            if !(composite || sv.vtype == VertexType::EntryPoint)
                || !(sv.vtype == VertexType::EntryPoint || s == g || (c.ix.is_inside(g, container) && !own_entry_point))
            {
                c.add(
                    &t.id,
                    Error,
                    "A local transition must go from a composite state to a vertex it contains.".into(),
                );
            }
        }
        if protocol {
            if !t.action.is_empty() {
                c.add(&t.id, Error, "Protocol transitions cannot have actions.".into());
            }
            if !t.guard.is_empty() {
                c.add(&t.id, Error, "Protocol transitions cannot have guards: use a precondition.".into());
            }
        } else if !t.precondition.is_empty() || !t.postcondition.is_empty() {
            c.add(&t.id, Error, "Preconditions and postconditions only apply to protocol state machines.".into());
        }
    }

    if protocol && js_trim(&model.context).is_empty() {
        c.add(
            "",
            Error,
            "A protocol state machine needs a context: the name of the classifier whose calls it describes.".into(),
        );
    }
    check_unguarded_conflicts(&mut c);
    check_orthogonal_regions(&mut c);
    check_pseudostate_cycles(&mut c);
    check_completion_cycles(&mut c);
    check_text(&mut c);
    check_reachability(&mut c);
    check_default_entries(&mut c);
    let mut checked_machine = None;
    if !c.issues.iter().any(|i| i.severity == Error) {
        match checked(&c) {
            Ok(m) => checked_machine = Some(m),
            // A rule is missing: the transition can't be generated.
            Err(id) => c.add(&id, Error, UNROUTED.into()),
        }
    }
    Validation { issues: c.issues, checked: checked_machine }
}

/// The machine of `c`, which has no errors, checked: its references resolve, its texts parse, its transitions are
/// routed. Err: the id of a transition, or vertex, whose route can't be worked out.
fn checked(c: &Checker) -> Result<Checked, String> {
    let model = c.model;
    let ix = &c.ix;
    let router = Router { ix };
    let vertex = |id: &str| ix.vertex(id).expect("the references of a machine without errors name vertices");
    // A state test gets its state's index.
    fn resolve(model: &FsmModel, c: &Option<Condition>) -> Option<Condition> {
        fn visit(model: &FsmModel, c: &mut Condition) {
            match c {
                Condition::Call { .. } => {}
                Condition::In { state, state_index } => *state_index = state_of(model, state),
                Condition::Not { arg } => visit(model, arg),
                Condition::And { args } | Condition::Or { args } => args.iter_mut().for_each(|a| visit(model, a)),
            }
        }
        let mut c = c.clone();
        if let Some(c) = &mut c {
            visit(model, c);
        }
        c
    }
    let mut transitions = Vec::new();
    for (i, (t, x)) in model.transitions.iter().zip(&c.texts.transitions).enumerate() {
        let by_precondition = ix.selected_by_precondition(t);
        let selector = if by_precondition { &x.precondition } else { &x.guard };
        let checked_precondition = model.kind == MachineKind::Protocol && !by_precondition;
        transitions.push(CheckedTransition {
            source: vertex(&t.source),
            target: vertex(&t.target),
            is_else: js_trim(ix.selector(t)) == "else",
            selector: resolve(model, selector),
            precondition: if checked_precondition { resolve(model, &x.precondition) } else { None },
            postcondition: resolve(model, &x.postcondition),
            action: x.action.clone(),
            route: router.transition(i).map_err(|_| t.id.clone())?,
        });
    }
    let target = |t: usize| transitions[t].target;
    let mut vertices = Vec::new();
    for ((v, x), texts) in model.vertices.iter().enumerate().zip(&c.texts.vertices) {
        let incoming = entering(ix, v);
        let next = goes_on_through(ix, v);
        let targets: Vec<usize> = next.iter().map(|&t| target(t)).collect();
        let route = match x.vtype {
            VertexType::Fork => {
                let targets: Vec<usize> = targets.iter().copied().filter(|&g| g != v).collect();
                router.fork(v, &targets)
            }
            VertexType::EntryPoint if ix.is_border(v) => router.entry_point(v, &targets),
            VertexType::Join => {
                let sources: Vec<usize> =
                    incoming.iter().map(|&t| transitions[t].source).filter(|&s| router.is_state(s)).collect();
                router.join(&sources, targets.first().copied())
            }
            _ => Ok(Route::default()),
        };
        vertices.push(CheckedVertex {
            owner: ix.owner_state(v),
            outgoing: (0..model.transitions.len()).filter(|&t| model.transitions[t].source == x.id).collect(),
            incoming: (0..model.transitions.len()).filter(|&t| model.transitions[t].target == x.id).collect(),
            next,
            entry: texts.entry.clone(),
            exit: texts.exit.clone(),
            activities: texts.activities.clone(),
            invariant: resolve(model, &texts.invariant),
            route: route.map_err(|_| x.id.clone())?,
        });
    }
    Ok(Checked { model: model.clone(), vertices, transitions })
}

/// The state or final state named `name`, which a state test names (the first one, if names repeat).
fn state_of(model: &FsmModel, name: &str) -> Option<usize> {
    model.vertices.iter().position(|v| v.name == name && matches!(v.vtype, VertexType::State | VertexType::Final))
}

// ------------------------------------------------------------------ compound transitions

/// Whether a compound transition (UML 14.2.3.8.4) reaching vertex `v` goes on with the transitions leaving `v`, inside
/// this machine. Every pseudostate does, but a terminate, an entry reference (the transition goes on inside the
/// submachine) and the machine's own entry and exit points (the transition enters or leaves the machine there).
/// States and final states end it. The rules walking compound transitions go through these vertices, and only these,
/// and so does the code model (`goes_on_through`, `CheckedVertex::next`).
fn goes_on(ix: &ModelIndex, v: usize) -> bool {
    let x = ix.v(v);
    match x.vtype {
        VertexType::Initial
        | VertexType::Choice
        | VertexType::Junction
        | VertexType::ShallowHistory
        | VertexType::DeepHistory
        | VertexType::Fork
        | VertexType::Join => true,
        VertexType::EntryPoint | VertexType::ExitPoint => ix.has_vertex(&x.parent),
        VertexType::ConnectionPointRef => x.point_kind == PointKind::Exit,
        VertexType::State | VertexType::Final | VertexType::Terminate | VertexType::Comment => false,
    }
}

/// The transitions leaving `v`, internal ones aside (indices in `model.transitions`): those starting a compound
/// transition there, or going on with it.
fn leaving(ix: &ModelIndex, v: usize) -> Vec<usize> {
    let id = &ix.v(v).id;
    let transitions = &ix.model.transitions;
    (0..transitions.len())
        .filter(|&i| transitions[i].source == *id && transitions[i].kind != TransitionKind::Internal)
        .collect()
}

/// The transitions entering `v`, internal ones aside.
fn entering(ix: &ModelIndex, v: usize) -> Vec<usize> {
    let id = &ix.v(v).id;
    let transitions = &ix.model.transitions;
    (0..transitions.len())
        .filter(|&i| transitions[i].target == *id && transitions[i].kind != TransitionKind::Internal)
        .collect()
}

/// The transitions a compound transition reaching `v` goes on through: those `leaving` it where it goes on
/// (`goes_on`), none where it ends. The rules walking compound transitions and the code model follow these.
fn goes_on_through(ix: &ModelIndex, v: usize) -> Vec<usize> {
    if goes_on(ix, v) { leaving(ix, v) } else { Vec::new() }
}

/// The vertices the transitions `t` go to.
fn targets(ix: &ModelIndex, t: Vec<usize>) -> Vec<usize> {
    t.into_iter().filter_map(|t| ix.vertex(&ix.model.transitions[t].target)).collect()
}

/// The vertices the transitions leaving `v` go to, internal transitions aside.
fn next_vertices(ix: &ModelIndex, v: usize) -> Vec<usize> {
    targets(ix, leaving(ix, v))
}

/// Whether the compound transition starting with `t` (from an initial or history pseudostate of `region`) ends inside
/// the region on every branch: its target and every vertex it goes on through are in the region or inside one of its
/// states. An unknown target has its own error.
fn ends_inside(ix: &ModelIndex, t: &Transition, region: &str) -> bool {
    let Some(g) = ix.vertex(&t.target) else { return true };
    let inside = |w: usize| std::iter::once(w).chain(ix.ancestors(w)).any(|a| ix.v(a).parent == region);
    walk(ix, [g], |_| false).order.into_iter().all(inside)
}

/// The vertices a walk reached, breadth first, each with the vertex it was first reached from (None for the first
/// ones).
struct Walk {
    order: Vec<usize>,
    from: HashMap<usize, Option<usize>>,
}

impl Walk {
    /// Breadth first from `first`, to the vertices `step` gives.
    fn new(first: impl IntoIterator<Item = usize>, step: impl Fn(usize) -> Vec<usize>) -> Walk {
        let mut from: HashMap<usize, Option<usize>> = HashMap::new();
        let mut order = Vec::new();
        for v in first {
            if let std::collections::hash_map::Entry::Vacant(e) = from.entry(v) {
                e.insert(None);
                order.push(v);
            }
        }
        let mut i = 0;
        while i < order.len() {
            for w in step(order[i]) {
                if let std::collections::hash_map::Entry::Vacant(e) = from.entry(w) {
                    e.insert(Some(order[i]));
                    order.push(w);
                }
            }
            i += 1;
        }
        Walk { order, from }
    }

    fn reached(&self, v: usize) -> bool {
        self.from.contains_key(&v)
    }

    /// The vertices from a first one to `v`, `v` included.
    fn path_to(&self, v: usize) -> Vec<usize> {
        let mut path = vec![v];
        while let Some(&Some(u)) = self.from.get(&path[0]) {
            path.insert(0, u);
        }
        path
    }
}

/// Walks compound transitions on from `first`, the vertices their first segments reach: through every vertex that
/// `goes_on`, unless `stop` ends the walk there.
fn walk(ix: &ModelIndex, first: impl IntoIterator<Item = usize>, stop: impl Fn(usize) -> bool) -> Walk {
    Walk::new(first, |v| if stop(v) { Vec::new() } else { targets(ix, goes_on_through(ix, v)) })
}

/// Pseudostates that transitions go through in a cycle: a compound transition taking the cycle would never reach a
/// state, and the code generator can't express it. One error per group of pseudostates linked by cycles, on its first
/// vertex, naming the shortest cycle through it.
fn check_pseudostate_cycles(c: &mut Checker) {
    let model = c.model;
    let ix = &c.ix;
    // The vertices a compound transition comes to `v` from.
    let previous = |v: usize| -> Vec<usize> {
        ix.incoming(&ix.v(v).id)
            .iter()
            .filter(|t| t.kind != TransitionKind::Internal)
            .filter_map(|t| ix.vertex(&t.source))
            .filter(|&w| goes_on(ix, w))
            .collect()
    };
    let mut done: HashSet<usize> = HashSet::new();
    let mut found: Vec<(usize, Vec<usize>)> = Vec::new();
    for (v, vertex) in model.vertices.iter().enumerate() {
        // A vertex whose id is used again later is not the one transitions refer to.
        if !goes_on(ix, v) || ix.vertex(&vertex.id) != Some(v) || done.contains(&v) {
            continue;
        }
        // The shortest cycle through v: the way the walk from it first comes back to it.
        let ahead = walk(ix, next_vertices(ix, v), |_| false);
        if !ahead.reached(v) {
            continue;
        }
        let behind = Walk::new([v], previous);
        done.extend(ahead.order.iter().copied().filter(|&u| behind.reached(u)));
        let mut cycle = vec![v];
        cycle.extend(ahead.path_to(v));
        found.push((v, cycle));
    }
    for (v, cycle) in found {
        let path: Vec<String> = cycle.iter().map(|&x| c.name(Some(x))).collect();
        let types: Vec<VertexType> = cycle.iter().map(|&x| model.vertices[x].vtype).collect();
        let msg = format!("{} form a cycle without a state: {}.", cycle_kinds(&types), path.join(" -> "));
        c.add(&model.vertices[v].id, Severity::Error, msg);
    }
}

/// A step of the machine that can follow another at once, without waiting for an event: a state completing (and its
/// completion transitions firing), or a submachine state entered by default (`None`) or through an entry point, whose
/// submachine may finish or leave through an exit point at once.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Step {
    Completes(usize),
    Enters(usize, Option<String>),
}

impl Step {
    fn vertex(&self) -> usize {
        match self {
            Step::Completes(v) | Step::Enters(v, _) => *v,
        }
    }
}

/// What a compound transition leads to at once: the steps that follow, and whether the machine may finish or leave
/// through its exit points (by name).
#[derive(Default)]
struct Leads {
    steps: Vec<Step>,
    finishes: bool,
    exits: Vec<String>,
}

/// The steps of a machine that follow each other at once (see `Step`). A state completes at once when it is simple
/// and has no do activity; a composite state, when its region reaches a final state and its other regions can (some
/// state of each has completion transitions to a final state); a submachine state, when its submachine finishes at
/// once (`SubmachineInfo::at_once`).
struct AtOnceGraph<'a, 'm> {
    ix: &'a ModelIndex<'m>,
    submachines: &'a HashMap<String, SubmachineInfo>,
}

impl AtOnceGraph<'_, '_> {
    fn completions(&self, v: usize) -> Vec<&Transition> {
        self.ix
            .outgoing(&self.ix.v(v).id)
            .into_iter()
            .filter(|t| t.triggers.is_empty() && t.kind != TransitionKind::Internal)
            .collect()
    }

    fn submachine(&self, v: usize, point: Option<&str>) -> AtOnce {
        let x = self.ix.v(v);
        let Some(info) = x.submachine.as_ref().and_then(|h| self.submachines.get(h)) else { return AtOnce::default() };
        match point {
            None => info.at_once.default.clone(),
            Some(p) => info.at_once.points.get(p).cloned().unwrap_or_default(),
        }
    }

    /// Whether some state of `region` can reach one of its final states through a completion transition alone (a
    /// compound one, through pseudostates).
    fn can_finish(&self, region: &str) -> bool {
        let ix = self.ix;
        let first = ix
            .children_of(region)
            .into_iter()
            .filter(|&v| ix.v(v).vtype == VertexType::State && ix.v(v).do_activity.is_empty())
            .flat_map(|v| self.completions(v))
            .filter_map(|t| ix.vertex(&t.target));
        walk(ix, first, |_| false).order.into_iter().any(|v| {
            let x = ix.v(v);
            x.vtype == VertexType::Final && x.parent == region
        })
    }

    /// The submachine state `v` entered with `got` from its submachine: it completes, or leaves through exit
    /// references.
    fn submachine_leads(
        &self,
        v: usize,
        got: &AtOnce,
        keep: &HashSet<usize>,
        leads: &mut Leads,
        seen: &mut HashSet<usize>,
    ) {
        let ix = self.ix;
        if got.finishes && ix.v(v).do_activity.is_empty() {
            leads.steps.push(Step::Completes(v));
        }
        for exit in &got.exits {
            for cp in ix.connection_points(v) {
                let x = ix.v(cp);
                if x.vtype == VertexType::ConnectionPointRef && x.point_kind == PointKind::Exit && &x.point_ref == exit
                {
                    self.follow(cp, keep, leads, seen);
                }
            }
        }
    }

    fn follow(&self, v: usize, keep: &HashSet<usize>, leads: &mut Leads, seen: &mut HashSet<usize>) {
        for t in self.ix.outgoing(&self.ix.v(v).id) {
            if t.kind != TransitionKind::Internal
                && let Some(n) = self.ix.vertex(&t.target)
            {
                self.reach(n, keep, leads, seen);
            }
        }
    }

    fn enter_default(&self, region: &str, keep: &HashSet<usize>, leads: &mut Leads, seen: &mut HashSet<usize>) {
        if let Some(i) = self.ix.initial_of(region) {
            self.reach(i, keep, leads, seen);
        }
    }

    /// What reaching `w` leads to at once, the states of `keep` staying active (they are not entered again).
    fn reach(&self, w: usize, keep: &HashSet<usize>, leads: &mut Leads, seen: &mut HashSet<usize>) {
        let ix = self.ix;
        if !seen.insert(w) {
            return;
        }
        // The states entered on the way to w: the regions not on the way are entered by default.
        let mut below = w;
        for a in ix.ancestors(w) {
            if keep.contains(&a) {
                break;
            }
            if !ix.is_border(below) {
                let on_the_way = ix.v(below).parent.clone();
                for r in &ix.v(a).regions {
                    if r.id != on_the_way {
                        self.enter_default(&r.id, keep, leads, seen);
                    }
                }
            }
            below = a;
        }
        let x = ix.v(w);
        match x.vtype {
            VertexType::State if x.submachine.is_some() => leads.steps.push(Step::Enters(w, None)),
            VertexType::State => {
                for r in &x.regions {
                    self.enter_default(&r.id, keep, leads, seen);
                }
                if x.regions.is_empty() && x.do_activity.is_empty() {
                    leads.steps.push(Step::Completes(w));
                }
            }
            VertexType::Final => match ix.owner_state(w) {
                Some(p) => {
                    let owner = ix.v(p);
                    if owner.do_activity.is_empty()
                        && owner.regions.iter().all(|r| r.id == x.parent || self.can_finish(&r.id))
                    {
                        leads.steps.push(Step::Completes(p));
                    }
                }
                None => {
                    if ix.model.regions.iter().all(|r| r.id == x.parent || self.can_finish(&r.id)) {
                        leads.finishes = true;
                    }
                }
            },
            VertexType::ConnectionPointRef if x.point_kind == PointKind::Entry => {
                if let Some(p) = ix.owner_state(w) {
                    leads.steps.push(Step::Enters(p, Some(x.point_ref.clone())));
                }
            }
            VertexType::ExitPoint if !ix.is_border(w) => leads.exits.push(x.name.clone()),
            VertexType::EntryPoint if ix.is_border(w) && ix.outgoing(&x.id).is_empty() => {
                if let Some(p) = ix.owner_state(w) {
                    self.reach(p, keep, leads, seen);
                }
            }
            VertexType::ShallowHistory | VertexType::DeepHistory => {
                // It may restore any state of its region (any state inside, for deep history), or enter by default.
                let region = x.parent.clone();
                let states: Vec<usize> = (0..ix.model.vertices.len())
                    .filter(|&v| ix.v(v).vtype == VertexType::State)
                    .filter(|&v| {
                        ix.v(v).parent == region
                            || (x.vtype == VertexType::DeepHistory
                                && ix.ancestors(v).iter().any(|&a| ix.v(a).parent == region))
                    })
                    .collect();
                for s in states {
                    self.reach(s, keep, leads, seen);
                }
                self.follow(w, keep, leads, seen);
                self.enter_default(&region, keep, leads, seen);
            }
            _ if goes_on(ix, w) => self.follow(w, keep, leads, seen),
            _ => {}
        }
    }

    /// What `step` leads to at once.
    fn leads(&self, step: &Step) -> Leads {
        let ix = self.ix;
        let mut leads = Leads::default();
        match step {
            Step::Completes(v) => {
                for t in self.completions(*v) {
                    let Some(w) = ix.vertex(&t.target) else { continue };
                    // The source's enclosing states stay active, and the source itself when the transition is local.
                    let mut keep: HashSet<usize> = ix.ancestors(*v).into_iter().collect();
                    if t.kind == TransitionKind::Local {
                        keep.insert(*v);
                    }
                    self.reach(w, &keep, &mut leads, &mut HashSet::new());
                }
            }
            Step::Enters(v, point) => {
                let got = self.submachine(*v, point.as_deref());
                let keep: HashSet<usize> = ix.ancestors(*v).into_iter().collect();
                self.submachine_leads(*v, &got, &keep, &mut leads, &mut HashSet::new());
            }
        }
        leads.steps.sort();
        leads.steps.dedup();
        leads
    }

    /// Every step reached from `start`'s steps, with what each leads to.
    fn closure(&self, start: &Leads) -> HashMap<Step, Leads> {
        let mut out: HashMap<Step, Leads> = HashMap::new();
        let mut queue: Vec<Step> = start.steps.clone();
        while let Some(s) = queue.pop() {
            if out.contains_key(&s) {
                continue;
            }
            let l = self.leads(&s);
            queue.extend(l.steps.iter().filter(|n| !out.contains_key(n)).cloned());
            out.insert(s, l);
        }
        out
    }
}

/// What entering `model` leads to at once, by default and through each of its entry points: whether it may finish,
/// and through which exit points it may leave, without waiting for an event. `submachines` is what is known of its
/// own submachines.
pub fn at_once(model: &FsmModel, submachines: &HashMap<String, SubmachineInfo>) -> MachineAtOnce {
    let ix = ModelIndex::new(model);
    let g = AtOnceGraph { ix: &ix, submachines };
    let summary = |start: Leads| -> AtOnce {
        let all = g.closure(&start);
        let mut exits: Vec<String> = start.exits.clone();
        exits.extend(all.values().flat_map(|l| l.exits.iter().cloned()));
        exits.sort();
        exits.dedup();
        AtOnce { finishes: start.finishes || all.values().any(|l| l.finishes), exits }
    };
    let none = HashSet::new();
    let mut start = Leads::default();
    let mut seen = HashSet::new();
    for r in &model.regions {
        g.enter_default(&r.id, &none, &mut start, &mut seen);
    }
    let default = summary(start);
    let mut points = HashMap::new();
    for (v, x) in model.vertices.iter().enumerate() {
        if x.vtype != VertexType::EntryPoint || ix.is_border(v) || ix.vertex(&x.id) != Some(v) {
            continue;
        }
        let mut start = Leads::default();
        let mut seen = HashSet::new();
        g.follow(v, &none, &mut start, &mut seen);
        // The top-level regions the point's transitions don't go into are entered by default.
        let targeted: HashSet<String> = ix
            .outgoing(&x.id)
            .iter()
            .filter_map(|t| ix.vertex(&t.target))
            .map(|t| {
                let mut top = t;
                while let Some(a) = ix.owner_state(top) {
                    top = a;
                }
                ix.v(top).parent.clone()
            })
            .collect();
        for r in model.regions.iter().filter(|r| !targeted.contains(&r.id)) {
            g.enter_default(&r.id, &none, &mut start, &mut seen);
        }
        points.insert(x.name.clone(), summary(start));
    }
    MachineAtOnce { default, points }
}

/// Steps that could follow each other forever without waiting for an event (see `Step`): a state's completion
/// transition enters a state that completes at once, whose completion transition leads back; or a submachine leaves at
/// once through an exit point whose transition enters it again. Guards don't help: none can change while the cycle
/// runs, but through its own actions. One error per group of steps linked by cycles, on the state of its first step,
/// naming the shortest cycle through it.
fn check_completion_cycles(c: &mut Checker) {
    let model = c.model;
    let g = AtOnceGraph { ix: &c.ix, submachines: c.submachines };
    // Every step of the machine: the states' completions, the submachine states' entries.
    let mut steps: Vec<Step> = Vec::new();
    for (v, x) in model.vertices.iter().enumerate() {
        if x.vtype != VertexType::State || c.ix.vertex(&x.id) != Some(v) {
            continue;
        }
        steps.push(Step::Completes(v));
        if x.submachine.is_some() {
            steps.push(Step::Enters(v, None));
            for cp in c.ix.connection_points(v) {
                let p = c.ix.v(cp);
                if p.vtype == VertexType::ConnectionPointRef && p.point_kind == PointKind::Entry {
                    steps.push(Step::Enters(v, Some(p.point_ref.clone())));
                }
            }
        }
    }
    steps.sort();
    steps.dedup();
    let next: HashMap<Step, Vec<Step>> = steps.iter().map(|s| (s.clone(), g.leads(s).steps)).collect();
    let step = |s: &Step| next.get(s).cloned().unwrap_or_else(|| g.leads(s).steps);
    let mut done: HashSet<Step> = HashSet::new();
    let mut found: Vec<Vec<Step>> = Vec::new();
    for v in &steps {
        if done.contains(v) {
            continue;
        }
        // Breadth first from v, with the step each was reached from; the shortest cycle ends with the first step
        // reached that leads back to v.
        let mut from: HashMap<Step, Option<Step>> = HashMap::from([(v.clone(), None)]);
        let mut order = vec![v.clone()];
        let mut i = 0;
        while i < order.len() {
            for w in step(&order[i]) {
                if !from.contains_key(&w) {
                    from.insert(w.clone(), Some(order[i].clone()));
                    order.push(w);
                }
            }
            i += 1;
        }
        let Some(last) = order.iter().find(|u| step(u).contains(v)).cloned() else { continue };
        // The steps on a cycle with v are reported with it.
        for u in &order {
            let mut back: HashSet<Step> = HashSet::from([u.clone()]);
            let mut queue = vec![u.clone()];
            while let Some(x) = queue.pop() {
                for y in step(&x) {
                    if back.insert(y.clone()) {
                        queue.push(y);
                    }
                }
            }
            if back.contains(v) {
                done.insert(u.clone());
            }
        }
        let mut cycle = vec![v.clone()];
        let mut u = Some(last);
        while let Some(x) = u.filter(|x| x != v) {
            u = from[&x].clone();
            cycle.insert(1, x);
        }
        cycle.push(v.clone());
        found.push(cycle);
    }
    for cycle in found {
        let mut path: Vec<String> = cycle.iter().map(|s| c.name(Some(s.vertex()))).collect();
        path.dedup();
        if path.len() == 1 {
            path.push(path[0].clone());
        }
        let msg = format!(
            "Completion transitions form a cycle: {}. The machine would take them forever, without waiting for an event.",
            path.join(" -> ")
        );
        c.add(&model.vertices[cycle[0].vertex()].id, Severity::Error, msg);
    }
}

/// The kinds of pseudostates in `cycle`: `Junctions`, `Junctions and choices`, ... (as in the code generator's error).
fn cycle_kinds(cycle: &[VertexType]) -> String {
    use VertexType::*;
    let kinds: [(&str, &[VertexType]); 6] = [
        ("junctions", &[Junction]),
        ("choices", &[Choice]),
        ("history pseudostates", &[ShallowHistory, DeepHistory]),
        ("entry points", &[EntryPoint]),
        ("exit points", &[ExitPoint]),
        ("forks", &[Fork]),
    ];
    let found: Vec<&str> =
        kinds.iter().filter(|(_, types)| cycle.iter().any(|t| types.contains(t))).map(|(kind, _)| *kind).collect();
    let text = match found.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => found.first().copied().unwrap_or_default().to_string(),
    };
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + chars.as_str())
}

/// Every two of `vertices` are in different regions of the innermost state (or the machine) containing both, as
/// the OCL of `transitions_outgoing` and `transitions_incoming` (14.5.6.7) asks: never one inside the other, nor in
/// one region of a state further out.
fn pairwise_orthogonal(c: &Checker, vertices: &[usize]) -> bool {
    vertices.iter().enumerate().all(|(i, &a)| {
        vertices[i + 1..].iter().all(|&b| {
            let around_b = c.ix.ancestors(b);
            let lca = c.ix.ancestors(a).into_iter().map(Some).chain(std::iter::once(None)).find(|o| match o {
                Some(s) => around_b.contains(s),
                None => true,
            });
            let Some(lca) = lca else { return false };
            match (c.ix.region_within(a, lca), c.ix.region_within(b, lca)) {
                (Some(ra), Some(rb)) => ra != rb,
                _ => false,
            }
        })
    })
}

/// Names are the identity of elements in the file: the rules of a name (no spaces, as ids and trace lines are
/// space-separated words), names unique in the machine (the machine's, the regions', the elements'), point names
/// unique on their owner. A state's only region may have no name.
fn check_names(c: &mut Checker) {
    use Severity::Error;
    let model = c.model;
    // The rules of one name; false when it breaks one (it is then not compared with the others).
    let rules = |c: &mut Checker, id: &str, name: &str, label: &str| -> bool {
        if name.is_empty() {
            c.add(id, Error, format!("Every {label} needs a name."));
            return false;
        }
        if name.contains('.') {
            c.add(id, Error, format!("Name '{name}' cannot contain '.'."));
            return false;
        }
        if name.chars().any(js_space) {
            c.add(id, Error, format!("Name '{name}' cannot contain spaces."));
            return false;
        }
        let last = name.chars().last().map_or(0, char::len_utf8);
        if name[..name.len() - last].contains('*') {
            c.add(id, Error, format!("Name '{name}' can contain '*' only as its last character."));
            return false;
        }
        true
    };
    let mut names: HashSet<String> = HashSet::new();
    let mut unique = |c: &mut Checker, id: &str, name: &str| {
        if !names.insert(name.to_string()) {
            c.add(id, Error, format!("Name '{name}' is used more than once in the state machine."));
        }
    };
    if rules(c, "", &model.name, "state machine") {
        unique(c, "", &model.name);
    }
    let region_names =
        |c: &mut Checker, regions: &[crate::model::Region], unique: &mut dyn FnMut(&mut Checker, &str, &str)| {
            for r in regions {
                if regions.len() < 2 && r.name.is_empty() {
                    continue;
                }
                if rules(c, &r.id, &r.name, "region") {
                    unique(c, &r.id, &r.name);
                }
            }
        };
    region_names(c, &model.regions, &mut unique);
    let mut points: HashSet<(&str, &str)> = HashSet::new();
    for v in &model.vertices {
        match v.vtype {
            VertexType::Initial | VertexType::ShallowHistory | VertexType::DeepHistory => {}
            VertexType::EntryPoint | VertexType::ExitPoint | VertexType::ConnectionPointRef => {
                let reference = v.vtype == VertexType::ConnectionPointRef;
                let name = if reference { v.point_ref.as_str() } else { v.name.as_str() };
                // A reference without a point is reported with the references.
                if (reference && name.is_empty()) || !rules(c, &v.id, name, type_label(v.vtype)) {
                    continue;
                }
                // `<owner>.initial`, `<owner>.history` and `<owner>.deepHistory` are references to pseudostates.
                if name == "initial" || name == "history" || name == "deepHistory" {
                    c.add(&v.id, Error, format!("A point cannot be named '{name}'."));
                } else if !points.insert((v.parent.as_str(), name)) {
                    let owner = match c.ix.vertex(&v.parent) {
                        Some(o) => c.name(Some(o)),
                        None => format!("'{}'", model.name),
                    };
                    c.add(&v.id, Error, format!("{owner} has two points named '{name}'."));
                }
            }
            _ => {
                if rules(c, &v.id, &v.name, type_label(v.vtype)) {
                    unique(c, &v.id, &v.name);
                }
                region_names(c, &v.regions, &mut unique);
            }
        }
    }
}

/// Behaviors and conditions are argument-less function calls; triggers are event names or after(...). Keeps what it
/// parses in `c.texts`.
fn check_text(c: &mut Checker) {
    let model = c.model;
    let protocol = model.kind == MachineKind::Protocol;
    // The text parsed; an error, and the default, when it breaks the grammar.
    fn parsed<T: Default>(c: &mut Checker, id: &str, what: &str, r: Result<T, String>) -> T {
        r.unwrap_or_else(|e| {
            c.add(id, Severity::Error, format!("{what}: {e}"));
            T::default()
        })
    }
    parsed(c, "", "Context of the state machine", expr::check_name(&model.context));
    for (vi, v) in model.vertices.iter().enumerate() {
        if v.vtype != VertexType::State {
            continue;
        }
        let n = c.name(Some(vi));
        let entry = parsed(c, &v.id, &format!("entry of {n}"), expr::parse_actions(&v.entry));
        let exit = parsed(c, &v.id, &format!("exit of {n}"), expr::parse_actions(&v.exit));
        let activities = parsed(c, &v.id, &format!("do of {n}"), expr::parse_actions(&v.do_activity));
        let invariant = parsed(c, &v.id, &format!("Invariant of {n}"), expr::parse_condition(&v.invariant));
        state_tests(c, &v.id, &format!("Invariant of {n}"), &invariant);
        c.texts.vertices[vi] = VertexTexts { entry, exit, activities, invariant };
        if !v.stereotype.is_empty() {
            parsed(c, &v.id, &format!("Stereotype of {n}"), expr::check_name(&v.stereotype));
        }
        for d in &v.deferrable {
            parsed(c, &v.id, &format!("Deferrable event of {n}"), expr::check_event(d));
        }
    }
    for (ti, t) in model.transitions.iter().enumerate() {
        let s = c.ix.vertex(&t.source).map(|s| c.ix.v(s).vtype);
        for trig in &t.triggers {
            parsed(c, &t.id, "Trigger", expr::check_trigger(trig));
        }
        let allow_else = c.ix.vertex(&t.source).is_some_and(|s| allows_else(&c.ix, s));
        let guard = parsed(c, &t.id, "Guard", expr::parse_guard(&t.guard, allow_else));
        let action = parsed(c, &t.id, "Action", expr::parse_actions(&t.action));
        // A protocol transition's precondition is its guard: `else` on a choice's or junction's branch.
        let pre = if protocol {
            expr::parse_guard(&t.precondition, allow_else)
        } else {
            expr::parse_condition(&t.precondition)
        };
        let precondition = parsed(c, &t.id, "Precondition", pre);
        let postcondition = parsed(c, &t.id, "Postcondition", expr::parse_condition(&t.postcondition));
        state_tests(c, &t.id, "Guard", &guard);
        state_tests(c, &t.id, "Precondition", &precondition);
        state_tests(c, &t.id, "Postcondition", &postcondition);
        c.texts.transitions[ti] = TransitionTexts { guard, precondition, postcondition, action };
        let times = t.triggers.iter().any(|x| expr::time_trigger_ms(x).is_some());
        if times && s.is_some_and(|s| s != VertexType::State) {
            c.add(
                &t.id,
                Severity::Error,
                "Time triggers (after) can only be used on transitions leaving a state.".into(),
            );
        }
    }
}

/// A state test `in(S)` of `condition` names a state of this machine.
fn state_tests(c: &mut Checker, id: &str, what: &str, condition: &Option<Condition>) {
    for name in condition.as_ref().map(Condition::state_tests).unwrap_or_default() {
        if state_of(c.model, &name).is_none() {
            c.add(id, Severity::Error, format!("{what}: '{name}' is not a state of the state machine."));
        }
    }
}

/// Whether the transitions leaving vertex `v` may have `else`: they are branches, of a choice, a junction, a state's exit
/// point or an exit reference.
pub fn allows_else(ix: &ModelIndex, v: usize) -> bool {
    let vx = ix.v(v);
    match vx.vtype {
        VertexType::Choice | VertexType::Junction => true,
        VertexType::ExitPoint => ix.has_vertex(&vx.parent),
        VertexType::ConnectionPointRef => vx.point_kind == PointKind::Exit,
        _ => false,
    }
}

/// The branches `out` of a `kind`: with several, every one needs a guard (an unguarded one would make the choice
/// arbitrary), and at most one is `else`.
fn branch_rules(c: &mut Checker, out: &[&Transition], kind: &str, protocol: bool) {
    if out.len() < 2 {
        return;
    }
    let what = if protocol { "precondition" } else { "guard" };
    let Some(first) = out.first() else { return };
    if out.iter().any(|t| js_trim(c.ix.selector(t)).is_empty()) {
        let a = if kind.starts_with('e') { "an" } else { "a" };
        let msg = format!(
            "Every branch of {a} {kind} with several outgoing transitions needs a {what}: use [else] for the default branch."
        );
        c.add(&first.source, Severity::Error, msg);
    }
    let elses: Vec<_> = out.iter().filter(|t| js_trim(c.ix.selector(t)) == "else").collect();
    for t in elses.iter().skip(1) {
        let a = if kind.starts_with('e') { "An" } else { "A" };
        c.add(&t.id, Severity::Error, format!("{a} {kind} can have at most one [else] branch."));
    }
}

/// Branches tested after their source state was left: with none to take, the machine would be stuck. They need an
/// `else`, unless one of them has no guard.
fn needs_else(c: &mut Checker, id: &str, out: &[&Transition], msg: String) {
    let open = !out.is_empty()
        && !out.iter().any(|t| js_trim(c.ix.selector(t)).is_empty())
        && !out.iter().any(|t| js_trim(c.ix.selector(t)) == "else");
    if open {
        c.add(id, Severity::Error, msg);
    }
}

/// The junctions and state exit points reached where the transition can no longer stay put (through any pseudostate
/// the compound transition goes on from, such as a state's entry point), with what they are reached after: after a choice or an exit reference, when their source state
/// has already been left; after an initial pseudostate, a history pseudostate's default, one of the machine's entry
/// points or a join, when there is no source state to stay in.
fn reached_after_leaving<'m>(c: &Checker<'m>) -> HashMap<&'m str, &'static str> {
    let ix = &c.ix;
    let origin = |v: usize| -> Option<&'static str> {
        let x = ix.v(v);
        match x.vtype {
            VertexType::Choice => Some("a choice"),
            VertexType::ConnectionPointRef if x.point_kind == PointKind::Exit => Some("an exit reference"),
            VertexType::Initial => Some("an initial pseudostate"),
            VertexType::ShallowHistory | VertexType::DeepHistory => Some("a history pseudostate"),
            VertexType::EntryPoint if !ix.has_vertex(&x.parent) => Some("an entry point of the machine"),
            VertexType::Join => Some("a join"),
            _ => None,
        }
    };
    let mut found: HashMap<&'m str, &'static str> = HashMap::new();
    for v in 0..c.model.vertices.len() {
        let Some(what) = origin(v) else { continue };
        // On to the next origin, which has its own walk.
        for w in walk(ix, next_vertices(ix, v), |w| origin(w).is_some()).order {
            let x = ix.v(w);
            if x.vtype == VertexType::Junction || (x.vtype == VertexType::ExitPoint && ix.has_vertex(&x.parent)) {
                found.entry(x.id.as_str()).or_insert(what);
            }
        }
    }
    found
}

/// The containers of `v`, innermost first: regions and states, by id (a point on a state's border is in the state,
/// in none of its regions).
fn containers(c: &Checker, v: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // The machine's own entry and exit points are on its border, in none of its regions.
    let vx = c.ix.v(v);
    if matches!(vx.vtype, VertexType::EntryPoint | VertexType::ExitPoint) && !c.ix.has_vertex(&vx.parent) {
        return out;
    }
    let mut cur = v;
    loop {
        let parent = &c.ix.v(cur).parent;
        if out.contains(parent) {
            break;
        }
        if let Some(owner) = c.ix.region_owner(parent) {
            out.push(parent.clone());
            let Some(o) = owner else { break };
            if out.contains(&c.ix.v(o).id) {
                break;
            }
            out.push(c.ix.v(o).id.clone());
            cur = o;
        } else if let Some(o) = c.ix.vertex(parent) {
            out.push(parent.clone());
            cur = o;
        } else {
            break;
        }
    }
    out
}

/// UML 14.2.3.9.6: no transition from one region to another of the same state (nor between top-level regions).
fn check_orthogonal_regions(c: &mut Checker) {
    let model = c.model;
    let mut found = Vec::new();
    for t in &model.transitions {
        let (Some(s), Some(g)) = (c.ix.vertex(&t.source), c.ix.vertex(&t.target)) else { continue };
        if t.kind == TransitionKind::Internal || s == g {
            continue;
        }
        let (cs, cg) = (containers(c, s), containers(c, g));
        let common = cs.iter().position(|x| cg.contains(x));
        let crossing = match common {
            // Both in top-level regions, but not the same one.
            None => {
                cs.last().is_some_and(|x| model.regions.iter().any(|r| r.id == *x))
                    && cg.last().is_some_and(|x| model.regions.iter().any(|r| r.id == *x))
            }
            // The innermost common container is a state, and each side is in one of its regions (not on its border).
            Some(i) => {
                let a = &cs[i];
                let j = cg.iter().position(|x| x == a).unwrap();
                c.ix.has_vertex(a)
                    && i > 0
                    && j > 0
                    && c.ix.region_owner(&cs[i - 1]).is_some()
                    && c.ix.region_owner(&cg[j - 1]).is_some()
            }
        };
        if crossing {
            let owner = common.map(|i| cs[i].clone());
            found.push((t.id.clone(), owner));
        }
    }
    for (id, owner) in found {
        let of = match owner.and_then(|o| c.ix.vertex(&o)) {
            Some(o) => c.name(Some(o)),
            None => "the state machine".to_string(),
        };
        c.add(&id, Severity::Error, format!("A transition cannot go from one orthogonal region of {of} to another."));
    }
}

/// Transitions that could fire together without a guard to choose between them: two leaving the same state on the
/// same trigger (or several completion transitions), and two in orthogonal regions of a state on the same event, both
/// leaving that state, with different outcomes (only the first in region order fires, and the other would never fire).
/// When one leaves the state and the other stays inside, both fire, the one staying first.
fn check_unguarded_conflicts(c: &mut Checker) {
    let model = c.model;
    let protocol = model.kind == MachineKind::Protocol;
    let what = if protocol { "preconditions" } else { "guards" };
    // A transition leaving a state is selected by its guard, or in a protocol machine by its precondition.
    let unguarded = |t: &Transition| js_trim(if protocol { &t.precondition } else { &t.guard }).is_empty();
    let mut found: Vec<(String, String)> = Vec::new();
    // Same state, same trigger. A completion transition has no trigger (key ""); time events by their delay.
    for (si, sv) in model.vertices.iter().enumerate() {
        if sv.vtype != VertexType::State {
            continue;
        }
        let mut seen: HashMap<String, usize> = HashMap::new();
        for t in c.ix.outgoing(&sv.id) {
            if !unguarded(t) {
                continue;
            }
            let keys: Vec<(String, String)> = if t.triggers.is_empty() {
                vec![(String::new(), String::new())]
            } else {
                t.triggers
                    .iter()
                    .map(|x| {
                        let x = js_trim(x);
                        let key = expr::time_trigger_ms(x).map_or_else(|| x.to_string(), |ms| format!("after {ms}"));
                        (key, x.to_string())
                    })
                    .collect()
            };
            for (key, text) in keys {
                let n = seen.entry(key.clone()).or_insert(0);
                *n += 1;
                if *n == 2 {
                    let msg = if key.is_empty() {
                        format!("{} has several completion transitions without {what}.", c.name(Some(si)))
                    } else {
                        format!("{} has several transitions on '{text}' without {what}.", c.name(Some(si)))
                    };
                    found.push((t.id.clone(), msg));
                }
            }
        }
    }
    // Orthogonal regions: two transitions on the same event, without guards, both leaving the state owning the
    // regions, to different targets or with different actions (only the first fires). An internal transition stays in
    // its state.
    // Each with its signal and call events, and `all`, which shares every one of them.
    let candidates: Vec<(&Transition, usize, usize, Vec<&str>)> = model
        .transitions
        .iter()
        .filter(|t| unguarded(t))
        .filter_map(|t| {
            let s = c.ix.vertex(&t.source)?;
            let g = if t.kind == TransitionKind::Internal { s } else { c.ix.vertex(&t.target)? };
            let events = t.triggers.iter().map(|x| js_trim(x)).filter(|x| expr::time_trigger_ms(x).is_none()).collect();
            (c.ix.v(s).vtype == VertexType::State).then_some((t, s, g, events))
        })
        .collect();
    let shared_event = |ea: &[&str], eb: &[&str]| -> Option<String> {
        let any = |e: &[&str]| e.contains(&expr::ANY_RECEIVE);
        let named = |e: &[&str]| e.iter().find(|x| **x != expr::ANY_RECEIVE).map(|x| x.to_string());
        match (any(ea), any(eb)) {
            (true, true) => Some(expr::ANY_RECEIVE.to_string()),
            (true, false) => named(eb),
            (false, true) => named(ea),
            (false, false) => ea.iter().find(|e| eb.contains(e)).map(|x| x.to_string()),
        }
    };
    let mut reported: HashSet<&str> = HashSet::new();
    for (i, (t2, s2, g2, e2)) in candidates.iter().enumerate() {
        let (t2, s2, g2) = (*t2, *s2, *g2);
        for (t1, s1, g1, e1) in &candidates[..i] {
            let (t1, s1, g1) = (*t1, *s1, *g1);
            if s1 == s2 || reported.contains(t2.id.as_str()) {
                continue;
            }
            let Some(event) = shared_event(e1, e2) else { continue };
            // The innermost state around both, if they are in different regions of it.
            let ancestors2 = c.ix.ancestors(s2);
            let Some(a) = c.ix.ancestors(s1).into_iter().find(|a| ancestors2.contains(a)) else { continue };
            let (r1, r2) = (c.ix.region_within(s1, Some(a)), c.ix.region_within(s2, Some(a)));
            if r1.is_none() || r1 == r2 {
                continue;
            }
            let aid = &c.ix.v(a).id;
            // Its target is the state, a point on its border (leaving it, or leaving and entering it again), or outside.
            let border = |g: usize| {
                let v = c.ix.v(g);
                &v.parent == aid && matches!(v.vtype, VertexType::EntryPoint | VertexType::ExitPoint)
            };
            let leaves = |g: usize| g == a || border(g) || !c.ix.is_inside(g, aid);
            // Whichever fires, the same happens: the state is left, the same action runs, the same target is entered.
            let same = t1.target == t2.target && js_trim(&t1.action) == js_trim(&t2.action);
            if !leaves(g1) || !leaves(g2) || same {
                continue;
            }
            let one = if protocol { "a precondition" } else { "a guard" };
            let msg = format!(
                "{} and {} both leave {} on '{event}': add {one} to one.",
                c.name(Some(s1)),
                c.name(Some(s2)),
                c.name(Some(a))
            );
            reported.insert(t2.id.as_str());
            found.push((t2.id.clone(), msg));
        }
    }
    for (id, msg) in found {
        c.add(&id, Severity::Error, msg);
    }
}

/// Every region entered by default needs an initial pseudostate (UML 14.2.3.2, 14.2.3.4.4–6): the machine's top-level
/// regions; the regions of a composite state targeted on its border; the regions of a state entered that no target
/// of the entering transition is in (another region entered explicitly, a fork or an entry point that doesn't reach
/// them); a history's region with nothing to restore and no default transition; the regions of the states a history
/// restores.
fn check_default_entries(c: &mut Checker) {
    let model = c.model;
    // The regions holding states but no initial pseudostate.
    let lacking: HashSet<&str> = all_regions(model)
        .into_iter()
        .map(|r| r.id.as_str())
        .filter(|&r| {
            let kids = || model.vertices.iter().filter(move |v| v.parent == r);
            !kids().any(|v| v.vtype == VertexType::Initial)
                && kids().any(|v| matches!(v.vtype, VertexType::State | VertexType::Final))
        })
        .collect();
    let lacks = |r: &crate::model::Region| lacking.contains(r.id.as_str());
    let mut flagged: Vec<(Option<usize>, String)> = Vec::new();
    let mut flag = |owner: Option<usize>, r: &crate::model::Region| {
        if lacks(r) && !flagged.iter().any(|(_, id)| *id == r.id) {
            flagged.push((owner, r.id.clone()));
        }
    };
    // A machine with entry points can be entered through them only (its generated code has no default start).
    let machine_entries =
        model.vertices.iter().any(|v| v.vtype == VertexType::EntryPoint && !c.ix.has_vertex(&v.parent));
    if !machine_entries {
        for r in &model.regions {
            flag(None, r);
        }
    }
    // The targets of each entering step, from its source: a fork's are taken together, and so are an entry point's.
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for t in &model.transitions {
        let (Some(s), Some(g)) = (c.ix.vertex(&t.source), c.ix.vertex(&t.target)) else { continue };
        if t.kind == TransitionKind::Internal || matches!(c.ix.v(s).vtype, VertexType::Fork | VertexType::EntryPoint) {
            continue;
        }
        if c.ix.v(g).vtype == VertexType::Fork {
            let targets = c.ix.outgoing(&c.ix.v(g).id).iter().filter_map(|o| c.ix.vertex(&o.target)).collect();
            groups.push((s, targets));
        } else {
            groups.push((s, vec![g]));
        }
    }
    for (vi, v) in model.vertices.iter().enumerate() {
        if v.vtype == VertexType::EntryPoint {
            // To its state's own exit point, the state is left at once: none of its regions is entered.
            let targets: Vec<usize> = c.ix.outgoing(&v.id).iter().filter_map(|o| c.ix.vertex(&o.target)).collect();
            if targets.iter().any(|&g| c.ix.v(g).vtype == VertexType::ExitPoint && c.ix.v(g).parent == v.parent) {
                continue;
            }
            groups.push((vi, targets));
        }
    }
    for (s, targets) in groups {
        let sid = c.ix.v(s).id.clone();
        // The states entered, with the regions a target is in.
        let mut entered: Vec<(usize, HashSet<&str>)> = Vec::new();
        for &x in &targets {
            let point_owner = c.ix.is_border(x).then(|| c.ix.owner_state(x)).flatten();
            for a in c.ix.ancestors(x) {
                if a == s || c.ix.is_inside(s, &c.ix.v(a).id) || c.ix.v(a).id == sid {
                    break;
                }
                let i = match entered.iter().position(|(e, _)| *e == a) {
                    Some(i) => i,
                    None => {
                        entered.push((a, HashSet::new()));
                        entered.len() - 1
                    }
                };
                if Some(a) == point_owner {
                    // Entered through one of its points: the point's own transitions say which regions.
                    entered[i].1.extend(c.ix.v(a).regions.iter().map(|r| r.id.as_str()));
                } else if let Some(r) = c.ix.region_within(x, Some(a)) {
                    entered[i].1.insert(r);
                }
            }
            // A composite state targeted on its border is entered by default (by its own local transition too); from
            // one of its entry points, the regions the point's transitions don't enter are, below.
            let xv = c.ix.v(x);
            let own_entry = c.ix.v(s).vtype == VertexType::EntryPoint && c.ix.v(s).parent == xv.id;
            if xv.vtype == VertexType::State && !own_entry {
                for r in &xv.regions {
                    flag(Some(x), r);
                }
            }
        }
        // An entry point's own state is entered too, when something enters through the point; the machine's own
        // entry point enters the machine: its top-level regions that the point doesn't reach start by default.
        let sv = c.ix.v(s);
        if sv.vtype == VertexType::EntryPoint {
            match c.ix.vertex(&sv.parent) {
                Some(a) if !c.ix.incoming(&sv.id).is_empty() => {
                    let explicit = targets.iter().filter_map(|&x| c.ix.region_within(x, Some(a))).collect();
                    entered.push((a, explicit));
                }
                Some(_) => {}
                None => {
                    let explicit: HashSet<&str> = targets.iter().filter_map(|&x| c.ix.region_within(x, None)).collect();
                    for r in &model.regions {
                        if !explicit.contains(r.id.as_str()) {
                            flag(None, r);
                        }
                    }
                }
            }
        }
        for (a, explicit) in entered {
            for r in &c.ix.v(a).regions {
                if !explicit.contains(r.id.as_str()) {
                    flag(Some(a), r);
                }
            }
        }
    }
    for v in &model.vertices {
        if !matches!(v.vtype, VertexType::ShallowHistory | VertexType::DeepHistory) || c.ix.incoming(&v.id).is_empty() {
            continue;
        }
        let Some(owner) = c.ix.region_owner(&v.parent) else { continue };
        let Some(region) = all_regions(model).into_iter().find(|r| r.id == v.parent) else { continue };
        if c.ix.outgoing(&v.id).is_empty() {
            flag(owner, region);
        }
        // A state the history restores is entered as by default where it has no history of its own.
        for k in c.ix.children_of(&v.parent) {
            if model.vertices[k].vtype == VertexType::State {
                for r in &model.vertices[k].regions {
                    flag(Some(k), r);
                }
            }
        }
    }
    // A submachine state entered on its border (or restored by a shallow history) starts its submachine by default.
    let mut started: Vec<usize> = Vec::new();
    for t in &model.transitions {
        if let Some(g) = c.ix.vertex(&t.target)
            && t.kind != TransitionKind::Internal
            && !started.contains(&g)
        {
            started.push(g);
        }
    }
    for v in &model.vertices {
        if v.vtype == VertexType::ShallowHistory && !c.ix.incoming(&v.id).is_empty() {
            for k in c.ix.children_of(&v.parent) {
                if !started.contains(&k) {
                    started.push(k);
                }
            }
        }
    }
    let mut no_default: Vec<(usize, String)> = Vec::new();
    for g in started {
        let Some(sub) = &c.ix.v(g).submachine else { continue };
        if let Some(info) = c.submachines.get(sub)
            && info.found
            && !info.default_entry
        {
            no_default.push((g, c.machine_name(sub)));
        }
    }
    for (owner, rid) in flagged {
        match owner {
            None => c.add("", Severity::Error, "The top-level region has no initial pseudostate.".into()),
            Some(o) => {
                let r = all_regions(model).into_iter().find(|r| r.id == rid).unwrap();
                let region = if r.name.is_empty() { "region".to_string() } else { format!("region '{}'", r.name) };
                let msg =
                    format!("{} is entered by default but its {region} has no initial pseudostate.", c.name(Some(o)));
                c.add(&c.ix.v(o).id.clone(), Severity::Error, msg);
            }
        }
    }
    for (g, sub) in no_default {
        let msg = format!(
            "{} is entered by default, but its submachine {sub} has no initial pseudostate: enter it through an entry point.",
            c.name(Some(g))
        );
        c.add(&c.ix.v(g).id.clone(), Severity::Error, msg);
    }
}

fn all_regions(model: &FsmModel) -> Vec<&crate::model::Region> {
    model.regions.iter().chain(model.vertices.iter().flat_map(|v| v.regions.iter())).collect()
}

fn check_reachability(c: &mut Checker) {
    let model = c.model;
    // Every top-level region is entered when the machine starts.
    let root_initials: Vec<Option<usize>> = model.regions.iter().map(|r| c.ix.initial_of(&r.id)).collect();
    // The machine can also be entered through its own entry points (from a referencing submachine state).
    let machine_entries: Vec<usize> = (0..model.vertices.len())
        .filter(|&i| {
            let v = &model.vertices[i];
            v.vtype == VertexType::EntryPoint && model.regions.iter().any(|r| r.id == v.parent)
        })
        .collect();
    if root_initials.iter().all(Option::is_none) && machine_entries.is_empty() {
        return;
    }
    let mut reached: HashSet<String> = HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let visit = |v: Option<usize>, reached: &mut HashSet<String>, queue: &mut std::collections::VecDeque<usize>| {
        if let Some(v) = v
            && reached.insert(model.vertices[v].id.clone())
        {
            queue.push_back(v);
        }
    };
    for &initial in &root_initials {
        visit(initial, &mut reached, &mut queue);
    }
    for e in machine_entries {
        visit(Some(e), &mut reached, &mut queue);
    }
    while let Some(vi) = queue.pop_front() {
        // Entering a vertex enters its enclosing states and their other orthogonal regions.
        for a in c.ix.ancestors(vi) {
            visit(Some(a), &mut reached, &mut queue);
        }
        let v = &model.vertices[vi];
        if v.vtype == VertexType::State {
            for r in &v.regions {
                visit(c.ix.initial_of(&r.id), &mut reached, &mut queue);
            }
            for cp in c.ix.connection_points(vi) {
                let p = &model.vertices[cp];
                if p.vtype == VertexType::ExitPoint
                    || (p.vtype == VertexType::ConnectionPointRef && p.point_kind == PointKind::Exit)
                {
                    visit(Some(cp), &mut reached, &mut queue);
                }
            }
        }
        for t in c.ix.outgoing(&v.id) {
            visit(c.ix.vertex(&t.target), &mut reached, &mut queue);
        }
    }
    for (vi, v) in model.vertices.iter().enumerate() {
        if v.vtype == VertexType::State && !reached.contains(&v.id) {
            let msg = format!("State {} can never be entered.", c.name(Some(vi)));
            c.add(&v.id, Severity::Error, msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Region, Transition, Vertex};

    /// A machine with states A and B, A entered first, and `vertices` (id, type, name, parent).
    fn machine(vertices: &[(&str, VertexType, &str, &str)]) -> FsmModel {
        let mut m = FsmModel {
            name: "M".into(),
            kind: MachineKind::Behavioral,
            context: String::new(),
            documentation: String::new(),
            regions: vec![Region::new("r", "")],
            vertices: vec![
                Vertex::new("A", VertexType::State, "A", "r"),
                Vertex::new("B", VertexType::State, "B", "r"),
                Vertex::new("i", VertexType::Initial, "", "r"),
            ],
            transitions: Vec::new(),
        };
        m.vertices.extend(vertices.iter().map(|&(id, t, name, parent)| Vertex::new(id, t, name, parent)));
        transition(&mut m, "i", "A", "");
        m
    }

    fn transition(m: &mut FsmModel, source: &str, target: &str, guard: &str) {
        let mut t = Transition::new(&format!("t{}", m.transitions.len()), source, target, TransitionKind::External);
        t.triggers = if source == "A" { vec!["e".into()] } else { Vec::new() };
        t.guard = guard.into();
        m.transitions.push(t);
    }

    fn cycles(m: &FsmModel) -> Vec<(String, &'static str, String)> {
        validate(m, &HashMap::new())
            .issues
            .into_iter()
            .filter(|i| i.message.contains("form a cycle"))
            .map(|i| (i.id, i.severity.as_str(), i.message))
            .collect()
    }

    #[test]
    fn choices_leading_to_each_other() {
        let mut m = machine(&[("c1", VertexType::Choice, "c1", "r"), ("c2", VertexType::Choice, "c2", "r")]);
        transition(&mut m, "A", "c1", "");
        transition(&mut m, "c1", "c2", "g()");
        transition(&mut m, "c1", "B", "else");
        transition(&mut m, "c2", "c1", "h()");
        transition(&mut m, "c2", "B", "else");
        let msg = "Choices form a cycle without a state: 'c1' -> 'c2' -> 'c1'.";
        assert_eq!(cycles(&m), vec![("c1".into(), "error", msg.into())]);
    }

    #[test]
    fn choice_targeting_itself() {
        let mut m = machine(&[("c", VertexType::Choice, "c", "r")]);
        transition(&mut m, "A", "c", "");
        transition(&mut m, "c", "c", "g()");
        transition(&mut m, "c", "B", "else");
        let msg = "Choices form a cycle without a state: 'c' -> 'c'.";
        assert_eq!(cycles(&m), vec![("c".into(), "error", msg.into())]);
    }

    #[test]
    fn unnamed_junction_and_choice() {
        let mut m = machine(&[("c", VertexType::Choice, "", "r"), ("j", VertexType::Junction, "", "r")]);
        transition(&mut m, "A", "j", "");
        transition(&mut m, "j", "c", "");
        transition(&mut m, "c", "j", "g()");
        transition(&mut m, "c", "B", "else");
        let msg = "Junctions and choices form a cycle without a state: choice -> junction -> choice.";
        assert_eq!(cycles(&m), vec![("c".into(), "error", msg.into())]);
    }

    #[test]
    fn one_issue_for_cycles_sharing_pseudostates() {
        let mut m = machine(&[
            ("j1", VertexType::Junction, "j1", "r"),
            ("j2", VertexType::Junction, "j2", "r"),
            ("j3", VertexType::Junction, "j3", "r"),
            ("j4", VertexType::Junction, "j4", "r"),
        ]);
        transition(&mut m, "A", "j1", "");
        transition(&mut m, "j1", "j2", "a()");
        transition(&mut m, "j1", "j3", "b()");
        transition(&mut m, "j1", "B", "else");
        transition(&mut m, "j2", "j4", "");
        transition(&mut m, "j4", "j1", "");
        transition(&mut m, "j3", "j1", "");
        let msg = "Junctions form a cycle without a state: 'j1' -> 'j3' -> 'j1'.";
        assert_eq!(cycles(&m), vec![("j1".into(), "error", msg.into())]);
    }

    #[test]
    fn loops_through_states_and_machine_entry_points() {
        let mut m = machine(&[
            ("c", VertexType::Choice, "c", "r"),
            ("ep", VertexType::EntryPoint, "ep", "r"),
            ("j", VertexType::Junction, "j", "r"),
        ]);
        transition(&mut m, "A", "c", "");
        transition(&mut m, "c", "A", "g()");
        transition(&mut m, "c", "B", "else");
        transition(&mut m, "ep", "j", "");
        transition(&mut m, "j", "ep", "g()");
        transition(&mut m, "j", "B", "else");
        assert!(cycles(&m).is_empty());
    }
}
