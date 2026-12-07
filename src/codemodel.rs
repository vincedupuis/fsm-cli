//! Turns a checked state machine (checked.rs) into a language-neutral code
//! model: everything a code template needs, with the UML semantics already
//! worked out: `to_code_model()`. docs/CODEGEN.md ("Code model reference")
//! documents it. Validation has ruled out every machine it couldn't translate.
//!
//! - The state hierarchy becomes tables (states, regions, their indices).
//! - Every transition becomes a list of steps (exit, call, enter, ...) in UML
//!   order: exits from the innermost active state up to the transition's
//!   domain, then effects, then entries down to the targets, with default
//!   entry of the other regions. Choices become `choice` steps evaluated at run
//!   time. Junctions are static: they are expanded into one transition per
//!   path, with the guards combined.
//! - Joins become a transition that needs all its source states completed.
//! - Guards are trees (`Condition`), never text in some target language.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde::{Serialize, Serializer};

use crate::checked::{Checked, Entered, Exits};
use crate::expressions::{self as expr, Condition};
use crate::model::{FsmModel, MachineKind, ModelIndex, PointKind, TransitionKind, VertexType, js_trim};
use crate::tables::{CodeTables, to_tables};

// ------------------------------------------------------------------ code model

/// A number as JavaScript prints it: integers without a fraction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Num(pub f64);

impl Serialize for Num {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0.fract() == 0.0 && self.0.abs() < 9_007_199_254_740_992.0 {
            s.serialize_i64(self.0 as i64)
        } else {
            s.serialize_f64(self.0)
        }
    }
}

impl std::fmt::Display for Num {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0.fract() == 0.0 && self.0.abs() < 9_007_199_254_740_992.0 {
            write!(f, "{}", self.0 as i64)
        } else {
            write!(f, "{}", self.0)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ref {
    pub name: String,
    pub index: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeModel {
    pub machine: CodeMachine,
    /// All regions, outermost first. The first ones are the machine's top-level regions.
    pub regions: Vec<CodeRegion>,
    pub top_regions: Vec<CodeRegion>,
    /// All states and final states, in depth-first order.
    pub states: Vec<Rc<CodeState>>,
    /// Named events this machine accepts, including those of its submachines.
    pub events: Vec<CodeEvent>,
    /// Time events: one per `after(...)` trigger text and source state.
    pub timers: Vec<CodeTimer>,
    /// Events, then timers, numbered from 0.
    pub signals: Vec<CodeSignal>,
    /// Functions called by entry/exit behaviors and effects.
    pub actions: Vec<String>,
    /// Functions called by guards, invariants and pre/postconditions.
    pub conditions: Vec<String>,
    /// Functions called by do activities.
    pub activities: Vec<String>,
    /// The do activities of the submachines, which `activityDone` also takes, named by the submachine state leading to
    /// them (`Run.work`).
    pub submachine_activities: Vec<CodeSubmachineActivity>,
    /// Everything that can fire, with its steps. Referenced by the candidates of the states.
    pub transitions: Vec<CodeTransition>,
    /// Distinct machines referenced by submachine states.
    pub submachines: Vec<CodeSubmachine>,
    /// The machine's own entry points (used when it is a submachine).
    pub entry_points: Vec<CodeEntryPoint>,
    /// The machine's own exit points.
    pub exit_points: Vec<CodeExitPoint>,
    /// Steps of the default entry into the machine.
    pub start: Vec<Step>,
    /// States with an invariant.
    pub invariants: Vec<Rc<CodeState>>,
    pub features: CodeFeatures,
    /// The machine as nested transition tables, for frameworks without transitions across composite states (see tables.rs).
    pub tables: CodeTables,
    /// The ids of the machine's own points by their names in the file, which connection point references name (a
    /// generated name included, which the code model clears): set by `generate`, not in the code model.
    #[serde(skip)]
    pub point_ids: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeMachine {
    /// Identifier (letters, digits, `_`).
    pub name: String,
    pub display_name: String,
    pub kind: &'static str,
    pub protocol: bool,
    /// The name of the classifier the machine belongs to ('' when none).
    pub context: String,
    pub documentation: String,
    /// Path of the `.fsm` file, as given to the generator.
    pub source_file: String,
    /// Hash of the model in the `.fsm` file (16 hex digits, see `read_machine` in format.rs); '' when not given.
    pub model_hash: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeRegion {
    pub index: usize,
    /// Unique identifier, e.g. `Root`, `On_region`, `Playing_audio`.
    pub name: String,
    pub display_name: String,
    pub top: bool,
    /// Owning state, or null for a top-level region.
    pub owner: Option<Ref>,
    pub owner_index: i64,
    pub states: Vec<Ref>,
    /// Default entry: the transition of the initial pseudostate. Empty when the region has none.
    pub default_steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeState {
    pub index: usize,
    /// Id of the state (derived from the names, see format.rs).
    pub id: String,
    /// Unique identifier among the states.
    pub name: String,
    pub display_name: String,
    /// `simple`, `composite`, `submachine`, `final`.
    pub kind: &'static str,
    pub is_final: bool,
    /// The region containing the state.
    pub region: Ref,
    pub region_index: usize,
    /// The enclosing state, or null at the top level.
    pub parent: Option<Ref>,
    pub parent_index: i64,
    pub depth: usize,
    pub regions: Vec<Ref>,
    /// Own entry: entry behavior, starting do activities and timers.
    pub entry: Vec<Step>,
    /// Own exit: stopping the submachine, timers and do activities, then the exit behavior.
    pub exit: Vec<Step>,
    pub activities: Vec<String>,
    pub timers: Vec<Ref>,
    /// Deferred events (signal refs).
    pub deferred: Vec<Ref>,
    pub invariant: Option<Condition>,
    pub stereotype: String,
    pub submachine: Option<SubmachineRef>,
    /// `immediate`, `activities`, `regions`, `submachine` or `never` (final states).
    pub completes: &'static str,
    /// Transitions triggered by events and timers, grouped by signal, in priority order.
    pub handlers: Vec<CodeHandler>,
    /// Completion transitions (no trigger).
    pub completion: Vec<CodeCandidate>,
    /// Submachine states: what to do when the submachine leaves through one of its exit points.
    pub exits: Vec<CodeExit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SubmachineRef {
    pub machine: String,
    pub href: String,
    /// The submachine can reach a terminate pseudostate (itself or through its own submachines): it then terminates
    /// this machine too.
    pub terminates: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeExit {
    pub point: String,
    pub candidates: Vec<CodeCandidate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeHandler {
    pub signal: String,
    pub signal_index: usize,
    pub kind: &'static str,
    pub candidates: Vec<CodeCandidate>,
    /// The last candidate has no condition at all, so the handler always takes a transition.
    pub exhaustive: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeCandidate {
    pub transition: String,
    pub transition_index: usize,
    pub guard: Option<Condition>,
    /// Protocol state machines: the transition is taken only when it holds; otherwise it is a protocol violation.
    pub precondition: Option<Condition>,
    /// Joins: every one of these states must be active and completed.
    pub requires: Vec<Ref>,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeTransition {
    pub index: usize,
    /// Id of the transition leaving the source (of the join for joins), derived from the names (see format.rs).
    pub id: String,
    pub name: String,
    /// Readable description, e.g. `Paused -> Stopped (after(5m))`.
    pub label: String,
    /// Pseudostates the transition goes through, in the order reached: those of its own way through junctions, and
    /// those of every branch of its choices.
    pub via: Vec<CodeVia>,
    /// `external`, `internal`, `local`, `join` or `exitPoint`.
    pub kind: &'static str,
    /// Main source state; the transition is skipped when it is no longer active.
    pub source: Ref,
    pub source_index: usize,
    /// The region whose active states the transition leaves (the outermost, through its choices too), -1 for none
    /// (an internal transition). Two transitions picked by one event conflict when one's region holds the other's
    /// (UML 14.2.3.9.3).
    pub exits_index: i64,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CodeVia {
    pub kind: &'static str,
    /// Name of the pseudostate, or of the state owning an entry/exit point (`On.fault`).
    pub name: String,
    pub id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeEvent {
    pub name: String,
    pub index: usize,
    pub signal_index: i64,
    /// False for events only handled by submachines.
    pub own: bool,
    /// Whether a trigger names it (of this machine or of a submachine); false for an event only deferred.
    pub triggered: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeTimer {
    pub name: String,
    pub index: usize,
    pub signal_index: i64,
    pub ms: Num,
    pub trigger: String,
    pub state: String,
    pub state_index: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeSignal {
    pub name: String,
    pub index: usize,
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeSubmachine {
    /// Machine name, used as the class name of the generated submachine.
    pub name: String,
    pub href: String,
    pub events: Vec<String>,
    pub entry_points: Vec<String>,
    pub exit_points: Vec<String>,
    /// It uses time events, itself or through its own submachines.
    pub timers: bool,
    /// It can be started by default (`features.defaultEntry`); else only through its entry points.
    pub default_entry: bool,
    /// Submachine states using it.
    pub states: Vec<Ref>,
    /// The activities its `activityDone` takes: its own and its submachines'.
    pub activities: Vec<CodeActivity>,
    /// It can reach a terminate pseudostate (itself or through its own submachines), which terminates this machine.
    pub terminates: bool,
}

/// An activity a machine's `activityDone` takes.
#[derive(Debug, Clone, Serialize)]
pub struct CodeActivity {
    /// As `activityDone` takes it: `work`, or `Run.work` for a submachine's.
    pub name: String,
    /// An identifier for it, unique among the machine's activities: `work`, `Run_work`.
    pub id: String,
}

/// A do activity of a submachine, which the machine's `activityDone` passes on to it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeSubmachineActivity {
    /// `<submachine state>.<activity>`: what `activityDone` takes.
    pub name: String,
    /// An identifier for it, unique among the machine's activities (`<state>_<activity id>`, with `_` added while
    /// another one has it).
    pub id: String,
    /// The submachine state.
    pub state: Ref,
    /// The submachine's machine name.
    pub submachine: String,
    /// The activity as the submachine's `activityDone` takes it, and its identifier there.
    pub activity: String,
    pub activity_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeEntryPoint {
    pub name: String,
    pub id: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeExitPoint {
    pub name: String,
    pub id: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeFeatures {
    /// The machine can be started by default: every top-level region has an initial pseudostate. Without it, it is
    /// entered through its entry points only.
    pub default_entry: bool,
    pub timers: bool,
    /// A submachine uses time events, itself or through its own submachines.
    pub submachine_timers: bool,
    /// `timers` or `submachineTimers`: the machine needs a clock.
    pub any_timers: bool,
    pub activities: bool,
    /// A submachine has do activities, itself or through its own submachines: `activityDone` takes them too.
    pub submachine_activities: bool,
    pub history: bool,
    pub deferral: bool,
    pub choices: bool,
    pub joins: bool,
    pub terminate: bool,
    pub submachines: bool,
    pub entry_points: bool,
    pub exit_points: bool,
    pub invariants: bool,
    pub preconditions: bool,
    pub postconditions: bool,
    /// Any constraint checked at run time (invariants, pre/postconditions).
    pub constraints: bool,
}

/// What a template prints. See docs/CODEGEN.md for the meaning of each kind.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Step {
    Call { action: String },
    StartActivity { activity: String },
    StopActivity { activity: String },
    StartTimer { timer: String, timer_index: usize, ms: Num },
    CancelTimer { timer: String, timer_index: usize },
    Exit { state: String, state_index: usize },
    ExitRegion { region: String, region_index: usize },
    Enter { state: String, state_index: usize },
    EnterRegion { region: String, region_index: usize },
    RestoreHistory { region: String, region_index: usize, deep: bool, default_steps: Vec<Step> },
    Choice { label: String, branches: Vec<ChoiceBranch>, has_else: bool, region: String, region_index: usize },
    StartSubmachine { state: String, state_index: usize, point: Option<String> },
    StopSubmachine { state: String, state_index: usize },
    ExitMachine { point: String },
    Terminate,
    Check { constraint: &'static str, element: String, condition: Condition },
    Transition { id: String, label: String },
}

impl Step {
    pub fn kind(&self) -> &'static str {
        match self {
            Step::Call { .. } => "call",
            Step::StartActivity { .. } => "startActivity",
            Step::StopActivity { .. } => "stopActivity",
            Step::StartTimer { .. } => "startTimer",
            Step::CancelTimer { .. } => "cancelTimer",
            Step::Exit { .. } => "exit",
            Step::ExitRegion { .. } => "exitRegion",
            Step::Enter { .. } => "enter",
            Step::EnterRegion { .. } => "enterRegion",
            Step::RestoreHistory { .. } => "restoreHistory",
            Step::Choice { .. } => "choice",
            Step::StartSubmachine { .. } => "startSubmachine",
            Step::StopSubmachine { .. } => "stopSubmachine",
            Step::ExitMachine { .. } => "exitMachine",
            Step::Terminate => "terminate",
            Step::Check { .. } => "check",
            Step::Transition { .. } => "transition",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoiceBranch {
    /// None for `else` (always last) or an unguarded branch.
    pub guard: Option<Condition>,
    pub is_else: bool,
    pub steps: Vec<Step>,
    /// Pseudostates the branch goes through after the choice, in the order reached.
    pub via: Vec<CodeVia>,
}

/// A choice step; `has_else` tells whether the last branch is always taken.
fn choice(label: String, branches: Vec<ChoiceBranch>, region: Ref) -> Step {
    let has_else = branches.last().is_some_and(|b| b.is_else || b.guard.is_none());
    Step::Choice { label, branches, has_else, region: region.name, region_index: region.index }
}

#[derive(Default)]
pub struct Options {
    /// Code models of the machines referenced by submachine states, keyed by href as written in the model.
    pub submachines: HashMap<String, Rc<CodeModel>>,
    /// Path of the `.fsm` file, shown in generated comments.
    pub source_file: String,
    /// Hash of the model in the `.fsm` file (see `read_machine` in format.rs), shown in generated comments.
    pub model_hash: String,
}

/// The code model of a checked machine.
pub fn to_code_model(checked: &Checked, options: &Options) -> CodeModel {
    let model = without_generated_names(&checked.model);
    Builder::new(&model, checked, options).build()
}

/// The model as the code model sees it: generated names (ending with `*`) are no
/// names, so that the code names such elements as it names unnamed ones (`Final`, `choice`, `entry`).
fn without_generated_names(model: &FsmModel) -> FsmModel {
    let mut m = model.clone();
    for v in &mut m.vertices {
        if v.name.ends_with('*') {
            v.name.clear();
        }
        for r in &mut v.regions {
            if r.name.ends_with('*') {
                r.name.clear();
            }
        }
    }
    for r in &mut m.regions {
        if r.name.ends_with('*') {
            r.name.clear();
        }
    }
    m
}

// ------------------------------------------------------------------ helpers

/// The outermost region whose active states `steps` leave (an exit of a state leaves its region's), -1 for none.
fn exits_region(steps: &[Step], states: &[Rc<CodeState>], regions: &[CodeRegion]) -> i64 {
    fn collect(steps: &[Step], states: &[Rc<CodeState>], out: &mut Vec<usize>) {
        for s in steps {
            match s {
                Step::Exit { state_index, .. } => out.push(states[*state_index].region_index),
                Step::ExitRegion { region_index, .. } => out.push(*region_index),
                Step::Choice { branches, .. } => {
                    for b in branches {
                        collect(&b.steps, states, out);
                    }
                }
                _ => {}
            }
        }
    }
    let depth = |mut r: usize| {
        let mut d = 0;
        while regions[r].owner_index >= 0 {
            r = states[regions[r].owner_index as usize].region_index;
            d += 1;
        }
        d
    };
    let mut found = Vec::new();
    collect(steps, states, &mut found);
    found.into_iter().min_by_key(|&r| depth(r)).map_or(-1, |r| r as i64)
}

/// A way through a compound transition: taken when `guard` holds, doing `steps`, through the pseudostates `via`.
#[derive(Clone)]
struct Alt {
    guard: Option<Condition>,
    steps: Vec<Step>,
    via: Vec<CodeVia>,
}

fn one(steps: Vec<Step>) -> Vec<Alt> {
    vec![Alt { guard: None, steps, via: Vec::new() }]
}

/// The pseudostates of `a`, then those of `b` not reached already.
fn join_via(a: &[CodeVia], b: &[CodeVia]) -> Vec<CodeVia> {
    let mut out = a.to_vec();
    out.extend(b.iter().filter(|v| !a.iter().any(|x| x.id == v.id)).cloned());
    out
}

/// The pseudostates of all of `ways`, in order.
fn union_via<'v>(ways: impl IntoIterator<Item = &'v Vec<CodeVia>>) -> Vec<CodeVia> {
    ways.into_iter().fold(Vec::new(), |all, via| join_via(&all, via))
}

fn and(a: Option<Condition>, b: Option<Condition>) -> Option<Condition> {
    let (a, b) = match (a, b) {
        (None, b) => return b,
        (a, None) => return a,
        (Some(a), Some(b)) => (a, b),
    };
    let mut args = Vec::new();
    for c in [a, b] {
        match c {
            Condition::And { args: inner } => args.extend(inner),
            c => args.push(c),
        }
    }
    Some(Condition::And { args })
}

fn or(mut list: Vec<Condition>) -> Option<Condition> {
    match list.len() {
        0 => None,
        1 => list.pop(),
        _ => Some(Condition::Or {
            args: list
                .into_iter()
                .flat_map(|c| match c {
                    Condition::Or { args } => args,
                    c => vec![c],
                })
                .collect(),
        }),
    }
}

fn not(c: Condition) -> Condition {
    match c {
        Condition::Not { arg } => *arg,
        c => Condition::Not { arg: Box::new(c) },
    }
}

/// Every combination of a way through `a` followed by a way through `b`.
fn seq(a: Vec<Alt>, b: Vec<Alt>) -> Vec<Alt> {
    let mut out = Vec::new();
    for x in &a {
        for y in &b {
            let mut steps = x.steps.clone();
            steps.extend(y.steps.iter().cloned());
            out.push(Alt { guard: and(x.guard.clone(), y.guard.clone()), steps, via: join_via(&x.via, &y.via) });
        }
    }
    out
}

/// Identifier made of letters a-z and A-Z, digits and `_` (any other run of characters as `_`), not starting with a digit.
pub fn ident(text: &str, fallback: &str) -> String {
    let mut s = String::new();
    let mut in_run = false;
    for c in js_trim(text).chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            s.push(c);
            in_run = false;
        } else if !in_run {
            s.push('_');
            in_run = true;
        }
    }
    let mut s = s.trim_matches('_').to_string();
    if s.is_empty() {
        s = fallback.to_string();
    }
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    s
}

/// `text` with every run of two or more `_` made one.
fn collapse_underscores(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    out
}

/// Makes names unique by appending _2, _3, ...
#[derive(Default)]
struct Names {
    used: HashSet<String>,
}

impl Names {
    fn take(&mut self, base: &str) -> String {
        let mut name = base.to_string();
        let mut i = 2;
        while self.used.contains(&name) {
            name = format!("{base}_{i}");
            i += 1;
        }
        self.used.insert(name.clone());
        name
    }
}

/// A set that keeps the order of insertion.
#[derive(Default)]
struct OrderedSet {
    list: Vec<String>,
    seen: HashSet<String>,
}

impl OrderedSet {
    fn add(&mut self, s: &str) {
        if self.seen.insert(s.to_string()) {
            self.list.push(s.to_string());
        }
    }
}

#[derive(Clone, Copy)]
enum SetKind {
    Actions,
    Activities,
}

fn type_name(t: VertexType) -> &'static str {
    match t {
        VertexType::Final => "final",
        VertexType::Choice => "choice",
        VertexType::Junction => "junction",
        VertexType::Fork => "fork",
        VertexType::Join => "join",
        VertexType::Terminate => "terminate",
        VertexType::ShallowHistory => "history",
        VertexType::DeepHistory => "deepHistory",
        VertexType::EntryPoint => "entry",
        VertexType::ExitPoint => "exit",
        VertexType::ConnectionPointRef => "point",
        VertexType::Initial => "initial",
        other => other.as_str(),
    }
}

/// A compiled transition (index in `transitions`), taken when the guard holds.
type Fireable = (usize, Option<Condition>);

struct RegionEntry<'a> {
    id: &'a str,
    name: &'a str,
    owner: Option<usize>,
    pos: usize,
}

// ------------------------------------------------------------------ builder

/// Builds the code model of a checked machine. Vertices and transitions are designated by their indices in the
/// machine; the checked machine resolves every reference and gives every text parsed, so nothing here can fail: a
/// broken assumption is an internal error.
struct Builder<'a> {
    /// The machine as the code model sees it (generated names cleared, see `to_code_model`).
    model: &'a FsmModel,
    checked: &'a Checked,
    options: &'a Options,
    ix: ModelIndex<'a>,
    top_region_ids: Vec<&'a str>,
    state_list: Vec<usize>,
    region_list: Vec<RegionEntry<'a>>,
    /// The index in `state_list` of each vertex that is a state or final state.
    state_index: Vec<Option<usize>>,
    region_index: HashMap<&'a str, usize>,
    state_names: Vec<String>,
    region_names: Vec<String>,

    signals: Vec<CodeSignal>,
    events: Vec<CodeEvent>,
    timers: Vec<CodeTimer>,
    timer_by_key: HashMap<String, usize>,
    actions: OrderedSet,
    conditions: OrderedSet,
    activities: OrderedSet,
    transitions: Vec<CodeTransition>,
    transition_names: Names,
    fire_cache: HashMap<String, Vec<Fireable>>,
    features: CodeFeatures,
    /// Pseudostates on the way being compiled: a checked machine has no cycle of them.
    pseudostate_path: Vec<usize>,
}

impl<'a> Builder<'a> {
    fn new(model: &'a FsmModel, checked: &'a Checked, options: &'a Options) -> Builder<'a> {
        Builder {
            model,
            checked,
            options,
            ix: ModelIndex::new(model),
            top_region_ids: model.regions.iter().map(|r| r.id.as_str()).collect(),
            state_list: Vec::new(),
            region_list: Vec::new(),
            state_index: vec![None; model.vertices.len()],
            region_index: HashMap::new(),
            state_names: Vec::new(),
            region_names: Vec::new(),
            signals: Vec::new(),
            events: Vec::new(),
            timers: Vec::new(),
            timer_by_key: HashMap::new(),
            actions: OrderedSet::default(),
            conditions: OrderedSet::default(),
            activities: OrderedSet::default(),
            transitions: Vec::new(),
            transition_names: Names::default(),
            fire_cache: HashMap::new(),
            features: CodeFeatures::default(),
            pseudostate_path: Vec::new(),
        }
    }

    fn walk(&mut self, region: &'a str, name: &'a str, owner: Option<usize>, pos: usize) {
        self.region_index.insert(region, self.region_list.len());
        self.region_list.push(RegionEntry { id: region, name, owner, pos });
        for v in self.ix.children_of(region) {
            let vx = self.ix.v(v);
            if !matches!(vx.vtype, VertexType::State | VertexType::Final) || self.ix.is_border(v) {
                continue;
            }
            self.state_index[v] = Some(self.state_list.len());
            self.state_list.push(v);
            for (i, r) in vx.regions.iter().enumerate() {
                self.walk(&r.id, &r.name, Some(v), i);
            }
        }
    }

    fn build(mut self) -> CodeModel {
        let m = self.model;
        // Structure, depth first.
        for (i, r) in m.regions.iter().enumerate() {
            self.walk(&r.id, &r.name, None, i);
        }
        self.name_states();
        self.name_regions();

        // Signals: named events first (own, then submachines'), then timers.
        for t in &m.transitions {
            // `all`, the any-receive trigger, is no event of its own.
            for trig in t.triggers.iter().filter(|x| js_trim(x) != expr::ANY_RECEIVE) {
                if expr::time_trigger_ms(trig).is_none() {
                    self.event(js_trim(trig), true, true);
                }
            }
        }
        for v in &m.vertices {
            for d in &v.deferrable {
                self.event(js_trim(d), true, false);
            }
        }
        let subs = self.submachine_models();
        for (_, sub) in &subs {
            for e in &sub.events {
                self.event(&e.name, false, e.triggered);
            }
        }
        for (t, tx) in m.transitions.iter().enumerate() {
            let s = self.source(t);
            if !self.is_state(s) {
                continue;
            }
            for trig in &tx.triggers {
                if expr::time_trigger_ms(trig).is_some() {
                    self.timer(s, trig);
                }
            }
        }
        self.signals = self
            .events
            .iter()
            .map(|e| CodeSignal { name: e.name.clone(), index: 0, kind: "event" })
            .chain(self.timers.iter().map(|t| CodeSignal { name: t.name.clone(), index: 0, kind: "timer" }))
            .collect();
        for (i, s) in self.signals.iter_mut().enumerate() {
            s.index = i;
        }
        for (i, e) in self.events.iter_mut().enumerate() {
            e.signal_index = i as i64;
        }
        let event_count = self.events.len();
        for (i, t) in self.timers.iter_mut().enumerate() {
            t.signal_index = (event_count + i) as i64;
        }

        let mut states = Vec::new();
        for i in 0..self.state_list.len() {
            states.push(Rc::new(self.state(self.state_list[i], i)));
        }
        let mut regions = Vec::new();
        for i in 0..self.region_list.len() {
            regions.push(self.region(i));
        }
        let mut entry_points = Vec::new();
        for v in self.machine_points(VertexType::EntryPoint) {
            entry_points.push(self.entry_point(v));
        }
        let exit_points: Vec<CodeExitPoint> = self
            .machine_points(VertexType::ExitPoint)
            .into_iter()
            .map(|v| CodeExitPoint { name: ident(&self.ix.v(v).name, "exit"), id: self.ix.v(v).id.clone() })
            .collect();
        self.features.entry_points = !entry_points.is_empty();
        self.features.exit_points = !exit_points.is_empty();
        self.features.submachines = !subs.is_empty();
        self.features.timers = !self.timers.is_empty();
        let uses_timers = |sub: &CodeModel| sub.features.timers || sub.features.submachine_timers;
        self.features.submachine_timers = subs.iter().any(|(_, s)| uses_timers(s));
        self.features.any_timers = self.features.timers || self.features.submachine_timers;
        self.features.activities = !self.activities.list.is_empty();
        self.features.default_entry = crate::model::has_default_entry(self.model);
        // A protocol machine reports the events it can't take.
        self.features.constraints = self.features.invariants
            || self.features.preconditions
            || self.features.postconditions
            || self.model.kind == MachineKind::Protocol;

        // What each submachine's activityDone takes, and the same activities as this machine's activityDone takes them.
        let accepted = |sub: &CodeModel| -> Vec<CodeActivity> {
            sub.activities
                .iter()
                .map(|a| CodeActivity { name: a.clone(), id: a.clone() })
                .chain(
                    sub.submachine_activities.iter().map(|a| CodeActivity { name: a.name.clone(), id: a.id.clone() }),
                )
                .collect()
        };
        let mut used: HashSet<String> = self.activities.list.iter().cloned().collect();
        let mut submachine_activities = Vec::new();
        for st in &states {
            let Some(r) = &st.submachine else { continue };
            let Some((_, sub)) = subs.iter().find(|(h, _)| h == &r.href) else { continue };
            for a in accepted(sub) {
                let mut id = format!("{}_{}", st.name, a.id);
                while !used.insert(id.clone()) {
                    id.push('_');
                }
                submachine_activities.push(CodeSubmachineActivity {
                    name: format!("{}.{}", st.name, a.name),
                    id,
                    state: Ref { name: st.name.clone(), index: st.index },
                    submachine: sub.machine.name.clone(),
                    activity: a.name,
                    activity_id: a.id,
                });
            }
        }
        self.features.submachine_activities = !submachine_activities.is_empty();

        let submachines = subs
            .iter()
            .map(|(href, sub)| CodeSubmachine {
                name: sub.machine.name.clone(),
                href: href.clone(),
                events: sub.events.iter().map(|e| e.name.clone()).collect(),
                entry_points: sub.entry_points.iter().map(|p| p.name.clone()).collect(),
                exit_points: sub.exit_points.iter().map(|p| p.name.clone()).collect(),
                timers: uses_timers(sub),
                terminates: sub.features.terminate,
                default_entry: sub.features.default_entry,
                states: states
                    .iter()
                    .filter(|s| s.submachine.as_ref().is_some_and(|x| &x.href == href))
                    .map(|s| Ref { name: s.name.clone(), index: s.index })
                    .collect(),
                activities: accepted(sub),
            })
            .collect();

        let start = self.top_region_ids.clone().into_iter().map(|r| self.enter_region_step(r)).collect();
        let mut transitions = std::mem::take(&mut self.transitions);
        for t in &mut transitions {
            t.exits_index = exits_region(&t.steps, &states, &regions);
        }
        let mut code = CodeModel {
            machine: CodeMachine {
                name: ident(&m.name, "StateMachine"),
                display_name: m.name.clone(),
                kind: m.kind.as_str(),
                protocol: m.kind == MachineKind::Protocol,
                context: m.context.clone(),
                documentation: m.documentation.clone(),
                source_file: self.options.source_file.clone(),
                model_hash: self.options.model_hash.clone(),
            },
            top_regions: regions.iter().filter(|r| r.top).cloned().collect(),
            regions,
            invariants: states.iter().filter(|s| s.invariant.is_some()).cloned().collect(),
            states,
            events: std::mem::take(&mut self.events),
            timers: std::mem::take(&mut self.timers),
            signals: std::mem::take(&mut self.signals),
            actions: std::mem::take(&mut self.actions.list),
            conditions: std::mem::take(&mut self.conditions.list),
            activities: std::mem::take(&mut self.activities.list),
            submachine_activities,
            transitions,
            submachines,
            entry_points,
            exit_points,
            start,
            features: self.features.clone(),
            tables: CodeTables::default(),
            point_ids: HashMap::new(),
        };
        code.tables = to_tables(&code);
        code
    }

    // -------------------------------------------------------------- names

    fn name_states(&mut self) {
        let base = |v: usize| {
            let v = self.ix.v(v);
            ident(&v.name, if v.vtype == VertexType::Final { "Final" } else { "State" })
        };
        let mut count: HashMap<String, usize> = HashMap::new();
        for &v in &self.state_list {
            *count.entry(base(v)).or_default() += 1;
        }
        let mut names = Names::default();
        for &v in &self.state_list {
            let mut name = base(v);
            if count[&name] > 1 {
                // Qualify duplicates with their enclosing states: On_Final, Playing_Idle.
                let mut path: Vec<String> =
                    self.ix.ancestors(v).iter().rev().map(|&a| ident(&self.ix.v(a).name, "State")).collect();
                if !path.is_empty() {
                    path.push(name);
                    name = path.join("_");
                }
            }
            self.state_names.push(names.take(&name));
        }
    }

    fn name_regions(&mut self) {
        let mut names = Names::default();
        for r in &self.region_list {
            let name = match r.owner {
                None => {
                    if self.model.regions.len() == 1 {
                        "Root".to_string()
                    } else {
                        format!("Root_{}", ident(r.name, &format!("region{}", r.pos + 1)))
                    }
                }
                Some(o) => {
                    let ov = self.ix.v(o);
                    let owner = &self.state_names[self.state_ref(o).index];
                    let suffix = if !r.name.is_empty() {
                        ident(r.name, "x")
                    } else if ov.regions.len() == 1 {
                        "region".to_string()
                    } else {
                        format!("region{}", r.pos + 1)
                    };
                    format!("{owner}_{suffix}")
                }
            };
            self.region_names.push(names.take(&name));
        }
    }

    fn state_ref(&self, v: usize) -> Ref {
        let index = self.state_index[v].expect("a state of a checked machine is in one of its regions");
        Ref { name: self.state_names[index].clone(), index }
    }

    fn region_ref(&self, id: &str) -> Ref {
        let index = self.region_index[id];
        Ref { name: self.region_names[index].clone(), index }
    }

    fn submachine(&self, href: Option<&str>) -> Option<&'a Rc<CodeModel>> {
        self.options.submachines.get(href.unwrap_or(""))
    }

    fn label(&self, v: usize) -> String {
        let vx = self.ix.v(v);
        if let Some(i) = self.state_index[v] {
            return self.state_names[i].clone();
        }
        if vx.vtype == VertexType::ConnectionPointRef {
            let owner = self.checked.vertices[v].owner;
            let sub = self.submachine(owner.and_then(|o| self.ix.v(o).submachine.as_deref()));
            let point = sub.and_then(|s| {
                let id = point_id(s, &vx.point_ref);
                s.entry_points
                    .iter()
                    .map(|p| (&p.id, &p.name))
                    .chain(s.exit_points.iter().map(|p| (&p.id, &p.name)))
                    .find(|(pid, _)| **pid == id)
                    .map(|(_, name)| name)
            });
            if let (Some(o), Some(point)) = (owner, point) {
                return format!("{}.{point}", self.label(o));
            }
        }
        if vx.name.is_empty() { type_name(vx.vtype).to_string() } else { vx.name.clone() }
    }

    // -------------------------------------------------------------- signals

    /// Registers a named event; all of them are known before the states are built.
    fn event(&mut self, name: &str, own: bool, triggered: bool) -> usize {
        if let Some(i) = self.events.iter().position(|e| e.name == name) {
            self.events[i].own |= own;
            self.events[i].triggered |= triggered;
            return i;
        }
        self.events.push(CodeEvent {
            name: name.to_string(),
            index: self.events.len(),
            signal_index: -1,
            own,
            triggered,
        });
        self.events.len() - 1
    }

    fn timer(&mut self, state: usize, trigger: &str) -> usize {
        let text: String = trigger.chars().filter(|c| !c.is_whitespace()).collect();
        let key = format!("{}|{text}", self.ix.v(state).id);
        if let Some(&known) = self.timer_by_key.get(&key) {
            return known;
        }
        let r = self.state_ref(state);
        let inner = text.strip_prefix("after(").and_then(|s| s.strip_suffix(')')).unwrap_or(&text);
        let mut name = ident(&format!("{}_after_{inner}", r.name), "x");
        while self.events.iter().any(|e| e.name == name) || self.timers.iter().any(|t| t.name == name) {
            name.push('_');
        }
        let timer = CodeTimer {
            name,
            index: self.timers.len(),
            signal_index: -1,
            ms: Num(expr::time_trigger_ms(&text).unwrap_or(0.0)),
            trigger: text,
            state: r.name,
            state_index: r.index,
        };
        self.timer_by_key.insert(key, timer.index);
        self.timers.push(timer);
        self.timers.len() - 1
    }

    fn signal_of(&mut self, state: usize, trigger: &str) -> CodeSignal {
        let index = if expr::time_trigger_ms(trigger).is_some() {
            let t = self.timer(state, trigger);
            self.timers[t].signal_index
        } else {
            let e = self.event(js_trim(trigger), true, true);
            self.events[e].signal_index
        };
        self.signals[index as usize].clone()
    }

    // -------------------------------------------------------------- text

    /// The calls of a behavior, listed in the machine's actions or activities.
    fn calls(&mut self, calls: &[String], into: SetKind) -> Vec<String> {
        let set = match into {
            SetKind::Actions => &mut self.actions,
            SetKind::Activities => &mut self.activities,
        };
        for c in calls {
            set.add(c);
        }
        calls.to_vec()
    }

    /// A constraint, its calls listed in the machine's conditions and its state tests given their states' indices.
    fn condition(&mut self, c: &Option<Condition>) -> Option<Condition> {
        fn visit(b: &Builder, c: &mut Condition, set: &mut OrderedSet) {
            match c {
                Condition::Call { name } => set.add(name),
                Condition::In { state_index, .. } => {
                    let v = state_index.expect("a checked machine's state tests name states");
                    *state_index = Some(b.state_ref(v).index);
                }
                Condition::Not { arg } => visit(b, arg, set),
                Condition::And { args } | Condition::Or { args } => {
                    for a in args {
                        visit(b, a, set);
                    }
                }
            }
        }
        let mut c = c.clone();
        if let Some(c) = &mut c {
            let mut set = std::mem::take(&mut self.conditions);
            visit(self, c, &mut set);
            self.conditions = set;
        }
        c
    }

    /// The condition selecting the transition (see `ModelIndex::selector`): its guard, or a branch's precondition in a
    /// protocol machine. None for `else`.
    fn guard_of(&mut self, t: usize) -> Option<Condition> {
        let checked = self.checked;
        self.condition(&checked.transitions[t].selector)
    }

    /// A protocol transition's postcondition, checked once it is taken: after the whole compound transition for the
    /// transition leaving the state, after the rest of the way for a branch.
    fn postcondition_of(&mut self, t: usize, label: &str) -> Option<Step> {
        if self.model.kind != MachineKind::Protocol {
            return None;
        }
        let checked = self.checked;
        let condition = self.condition(&checked.transitions[t].postcondition)?;
        self.features.postconditions = true;
        Some(Step::Check { constraint: "postcondition", element: label.to_string(), condition })
    }

    /// A branch's way, with its postcondition (protocol machines).
    fn branch_segment(&mut self, t: usize) -> Vec<Alt> {
        let ways = self.segment(t);
        let label = self.transition_label(t);
        match self.postcondition_of(t, &label) {
            Some(check) => seq(ways, one(vec![check])),
            None => ways,
        }
    }

    fn is_else(&self, t: usize) -> bool {
        self.checked.transitions[t].is_else
    }

    /// Taking the transition (one segment of a compound transition): its `transition` step, for tracing, then its
    /// effect.
    fn effect(&mut self, t: usize) -> Vec<Step> {
        let label = self.transition_label(t);
        let checked = self.checked;
        let calls = self.calls(&checked.transitions[t].action, SetKind::Actions);
        let mut steps = vec![Step::Transition { id: self.model.transitions[t].id.clone(), label }];
        steps.extend(calls.into_iter().map(|action| Step::Call { action }));
        steps
    }

    fn transition_label(&self, t: usize) -> String {
        let s = self.label(self.source(t));
        let g = self.label(self.target(t));
        let triggers = &self.model.transitions[t].triggers;
        if triggers.is_empty() { format!("{s} -> {g}") } else { format!("{s} -> {g} ({})", triggers.join(", ")) }
    }

    // -------------------------------------------------------------- geometry of the hierarchy

    fn source(&self, t: usize) -> usize {
        self.checked.transitions[t].source
    }

    fn target(&self, t: usize) -> usize {
        self.checked.transitions[t].target
    }

    /// The state owning `v`: around it, or with `v` on its border.
    fn owner(&self, v: usize) -> Option<usize> {
        self.checked.vertices[v].owner
    }

    fn is_state(&self, v: usize) -> bool {
        self.state_index[v].is_some()
    }

    // -------------------------------------------------------------- steps

    fn enter_step(&self, v: usize) -> Step {
        let r = self.state_ref(v);
        Step::Enter { state: r.name, state_index: r.index }
    }

    fn exit_step(&self, v: usize) -> Step {
        let r = self.state_ref(v);
        Step::Exit { state: r.name, state_index: r.index }
    }

    fn enter_region_step(&self, id: &str) -> Step {
        let r = self.region_ref(id);
        Step::EnterRegion { region: r.name, region_index: r.index }
    }

    fn exit_region_step(&self, id: &str) -> Step {
        let r = self.region_ref(id);
        Step::ExitRegion { region: r.name, region_index: r.index }
    }

    /// `alts` as steps: a choice evaluated in `region` when there are several ways.
    fn alts_to_steps(&mut self, mut alts: Vec<Alt>, label: &str, region: &str) -> Vec<Step> {
        if alts.len() == 1 && alts[0].guard.is_none() {
            return alts.pop().unwrap().steps;
        }
        self.features.choices = true;
        let branches = alts
            .into_iter()
            .map(|a| ChoiceBranch { guard: a.guard, is_else: false, steps: a.steps, via: a.via })
            .collect();
        vec![choice(label.to_string(), branches, self.region_ref(region))]
    }

    /// The pseudostate `v` as an element of `via`.
    fn via_of(&self, v: usize) -> CodeVia {
        let vx = self.ix.v(v);
        let on_border = vx.vtype != VertexType::ConnectionPointRef && self.ix.is_border(v);
        let name = match self.owner(v) {
            Some(o) if on_border => format!("{}.{}", self.label(o), self.label(v)),
            _ => self.label(v),
        };
        CodeVia { kind: vx.vtype.as_str(), name, id: vx.id.clone() }
    }

    /// The steps exiting `exits`.
    fn exits(&self, exits: &Exits) -> Vec<Step> {
        match exits {
            Exits::States(states) => states.iter().map(|&s| self.exit_step(s)).collect(),
            Exits::Regions(regions) => regions.iter().map(|r| self.exit_region_step(r)).collect(),
        }
    }

    /// The ways of entering `enters`, region after region.
    fn enters(&mut self, enters: &'a [(String, Entered)]) -> Vec<Alt> {
        let mut alts = one(Vec::new());
        for (region, entered) in enters {
            let ways = self.enter(region, entered);
            alts = seq(alts, ways);
        }
        alts
    }

    /// The ways of entering `region` (currently inactive) as `entered` says.
    fn enter(&mut self, region: &'a str, entered: &'a Entered) -> Vec<Alt> {
        match entered {
            Entered::Default => one(vec![self.enter_region_step(region)]),
            Entered::At(v) => self.reach(*v, region),
            Entered::State(state, regions) => seq(one(vec![self.enter_step(*state)]), self.enters(regions)),
        }
    }

    /// One segment of a compound transition: taking transition `t` from its source (a state, or a pseudostate already
    /// reached), along its route.
    fn segment(&mut self, t: usize) -> Vec<Alt> {
        let checked = self.checked;
        let route = &checked.transitions[t].route;
        let mut steps = self.exits(&route.exits);
        steps.extend(self.effect(t));
        steps.extend(route.exits_after.map(|o| self.exit_step(o)));
        seq(one(steps), self.enters(&route.enters))
    }

    /// Arriving at `v`, which sits directly in `region`: every way on from it goes through it.
    fn reach(&mut self, v: usize, region: &str) -> Vec<Alt> {
        let vx = self.ix.v(v);
        let machine_point =
            matches!(vx.vtype, VertexType::EntryPoint | VertexType::ExitPoint) && self.owner(v).is_none();
        if matches!(vx.vtype, VertexType::State | VertexType::Final | VertexType::Initial | VertexType::Terminate)
            || machine_point
        {
            return self.arrive(v, region);
        }
        assert!(!self.pseudostate_path.contains(&v), "a checked machine has no cycle of pseudostates");
        self.pseudostate_path.push(v);
        let own = [self.via_of(v)];
        let alts = self.arrive(v, region);
        self.pseudostate_path.pop();
        alts.into_iter().map(|a| Alt { via: join_via(&own, &a.via), ..a }).collect()
    }

    /// The ways on from `v` (see reach()), through the transitions the compound transition goes on through there.
    fn arrive(&mut self, v: usize, region: &str) -> Vec<Alt> {
        let vx = self.ix.v(v);
        let next = &self.checked.vertices[v].next;
        match vx.vtype {
            VertexType::State => {
                let mut alts = one(vec![self.enter_step(v)]);
                for r in &vx.regions {
                    alts = seq(alts, one(vec![self.enter_region_step(&r.id)]));
                }
                if vx.submachine.is_some() {
                    alts = seq(alts, one(vec![self.start_submachine(v, None)]));
                }
                alts
            }
            VertexType::Final => one(vec![self.enter_step(v)]),
            VertexType::EntryPoint => {
                let Some(owner) = self.owner(v) else {
                    return one(Vec::new()); // the machine's own entry point: see entry_point()
                };
                // Its state is entered, its transitions are taken, then its state's regions are entered.
                let mut steps = vec![self.enter_step(owner)];
                for &t in next {
                    steps.extend(self.effect(t));
                }
                seq(one(steps), self.enters(&self.checked.vertices[v].route.enters))
            }
            VertexType::ConnectionPointRef => {
                if vx.point_kind == PointKind::Exit {
                    return one(Vec::new());
                }
                let owner = self.owner(v).expect("a connection point reference is on a submachine state");
                let point = self.point_name(owner, v, PointKind::Entry);
                one(vec![self.enter_step(owner), self.start_submachine(owner, Some(point))])
            }
            VertexType::ExitPoint => {
                if self.owner(v).is_none() {
                    return one(vec![Step::ExitMachine { point: ident(&vx.name, "exit") }]);
                }
                // The owner was exited on the way here; continue with the transitions leaving the point.
                self.branches(v)
            }
            VertexType::Choice => {
                self.features.choices = true;
                let ordered: Vec<usize> = next
                    .iter()
                    .filter(|&&t| !self.is_else(t))
                    .chain(next.iter().filter(|&&t| self.is_else(t)))
                    .copied()
                    .collect();
                let r = self.region_ref(region);
                let label = format!("choice in {}", r.name);
                let mut branches = Vec::new();
                for t in ordered {
                    let guard = self.guard_of(t);
                    let ways = self.branch_segment(t);
                    let via = union_via(ways.iter().map(|w| &w.via));
                    let steps = self.alts_to_steps(ways, &label, region);
                    branches.push(ChoiceBranch { guard, is_else: self.is_else(t), steps, via });
                }
                // One way through the choice, going through the pseudostates of all its branches.
                let via = union_via(branches.iter().map(|b| &b.via));
                vec![Alt { guard: None, steps: vec![choice(label, branches, r)], via }]
            }
            VertexType::Junction => self.branches(v),
            VertexType::ShallowHistory | VertexType::DeepHistory => {
                self.features.history = true;
                let r = self.region_ref(region);
                let (default_steps, via) = match next.first() {
                    Some(&t) => {
                        let ways = self.segment(t);
                        let via = union_via(ways.iter().map(|w| &w.via));
                        (self.alts_to_steps(ways, "history default", region), via)
                    }
                    None => (vec![self.enter_region_step(region)], Vec::new()),
                };
                let step = Step::RestoreHistory {
                    region: r.name,
                    region_index: r.index,
                    deep: vx.vtype == VertexType::DeepHistory,
                    default_steps,
                };
                vec![Alt { guard: None, steps: vec![step], via }]
            }
            VertexType::Fork => {
                // Its transitions are taken together.
                let route = &self.checked.vertices[v].route;
                let mut steps = self.exits(&route.exits);
                for &t in next {
                    steps.extend(self.effect(t));
                }
                seq(one(steps), self.enters(&route.enters))
            }
            VertexType::Terminate => {
                self.features.terminate = true;
                one(vec![Step::Terminate])
            }
            // Joins are compiled as a whole (see join()); initial pseudostates only start regions.
            _ => one(Vec::new()),
        }
    }

    /// The transitions a static pseudostate (junction, state exit point) goes on through, as alternative ways.
    fn branches(&mut self, v: usize) -> Vec<Alt> {
        let outs = &self.checked.vertices[v].next;
        if outs.is_empty() {
            return one(Vec::new());
        }
        let guarded: Vec<usize> = outs.iter().copied().filter(|&t| !self.is_else(t)).collect();
        let guards: Vec<Option<Condition>> = guarded.iter().map(|&t| self.guard_of(t)).collect();
        let mut out = Vec::new();
        for (i, &t) in guarded.iter().enumerate() {
            let segment = self.branch_segment(t);
            out.extend(seq(vec![Alt { guard: guards[i].clone(), steps: Vec::new(), via: Vec::new() }], segment));
        }
        if let Some(&else_t) = outs.iter().find(|&&t| self.is_else(t)) {
            let others = or(guards.into_iter().flatten().collect());
            let segment = self.branch_segment(else_t);
            out.extend(seq(vec![Alt { guard: others.map(not), steps: Vec::new(), via: Vec::new() }], segment));
        }
        out
    }

    fn start_submachine(&self, state: usize, point: Option<String>) -> Step {
        let r = self.state_ref(state);
        Step::StartSubmachine { state: r.name, state_index: r.index, point }
    }

    // -------------------------------------------------------------- submachines

    fn submachine_models(&self) -> Vec<(String, Rc<CodeModel>)> {
        let mut out: Vec<(String, Rc<CodeModel>)> = Vec::new();
        for &v in &self.state_list {
            let Some(href) = &self.ix.v(v).submachine else { continue };
            if out.iter().any(|(h, _)| h == href) {
                continue;
            }
            let sub = self.options.submachines.get(href).expect("the code models of a machine's submachines are given");
            out.push((href.clone(), sub.clone()));
        }
        out
    }

    fn point_name(&self, owner: usize, r: usize, kind: PointKind) -> String {
        let rv = self.ix.v(r);
        let sub =
            self.submachine(self.ix.v(owner).submachine.as_deref()).expect("a submachine state's machine is given");
        let id = point_id(sub, &rv.point_ref);
        let found = match kind {
            PointKind::Entry => sub.entry_points.iter().find(|p| p.id == id).map(|p| p.name.clone()),
            PointKind::Exit => sub.exit_points.iter().find(|p| p.id == id).map(|p| p.name.clone()),
        };
        found.expect("a checked connection point reference names a point of its submachine")
    }

    // -------------------------------------------------------------- transitions

    /// The fireable transitions for `t` from `pos`: one per way through its junctions.
    fn fireables(
        &mut self,
        key: String,
        t: usize,
        pos: usize,
        prefix: Vec<Step>,
        kind: &'static str,
        label: &str,
    ) -> Vec<Fireable> {
        if let Some(cached) = self.fire_cache.get(&key) {
            return cached.clone();
        }
        let own = if self.is_state(pos) { Vec::new() } else { vec![self.via_of(pos)] };
        let segment = self.segment(t);
        let mut alts = seq(one(prefix), segment);
        if let Some(check) = self.postcondition_of(t, label) {
            alts = seq(alts, one(vec![check]));
        }
        let source = self.owner_state_of(pos);
        let target = self.label(self.target(t));
        let trig = match self.model.transitions[t].triggers.first() {
            Some(trig) => trig.clone(),
            None if kind == "exitPoint" => self.label(pos).rsplit('.').next().unwrap_or("").to_string(),
            None => "done".to_string(),
        };
        let base = collapse_underscores(&ident(&format!("{}_{trig}_{target}", source.name), "x"));
        let count = alts.len();
        let mut list = Vec::new();
        for (i, a) in alts.into_iter().enumerate() {
            let name = self.transition_names.take(&if count > 1 { format!("{base}_{}", i + 1) } else { base.clone() });
            let index = self.transitions.len();
            self.transitions.push(CodeTransition {
                index,
                id: self.model.transitions[t].id.clone(),
                name,
                label: label.to_string(),
                via: join_via(&own, &a.via),
                kind,
                source_index: source.index,
                exits_index: -1,
                source: source.clone(),
                steps: a.steps,
            });
            list.push((index, a.guard));
        }
        self.fire_cache.insert(key, list.clone());
        list
    }

    /// The state a transition from `pos` leaves: `pos`, or the state it is on the border of.
    fn owner_state_of(&self, pos: usize) -> Ref {
        if self.is_state(pos) {
            return self.state_ref(pos);
        }
        self.state_ref(self.owner(pos).expect("a transition starting a compound transition leaves a state"))
    }

    fn candidates(
        &mut self,
        t: usize,
        pos: usize,
        prefix: Vec<Step>,
        kind: Option<&'static str>,
    ) -> Vec<CodeCandidate> {
        let label = self.transition_label(t);
        let guard = self.guard_of(t);
        // A protocol transition leaving a state: its precondition is checked (a protocol violation when false). Leaving
        // anything else, its precondition selects it, as its guard (`guard_of`).
        let checked = self.checked;
        let pre = self.condition(&checked.transitions[t].precondition);
        if pre.is_some() {
            self.features.preconditions = true;
        }
        let k = kind.unwrap_or(match self.model.transitions[t].kind {
            TransitionKind::Internal => "internal",
            TransitionKind::Local => "local",
            TransitionKind::External => "external",
        });
        let key = format!("{}|{}", self.model.transitions[t].id, self.ix.v(pos).id);
        let fireables = self.fireables(key, t, pos, prefix, k, &label);
        fireables
            .into_iter()
            .map(|(tr, g)| CodeCandidate {
                transition: self.transitions[tr].name.clone(),
                transition_index: tr,
                guard: and(guard.clone(), g),
                precondition: pre.clone(),
                requires: Vec::new(),
                label: label.clone(),
            })
            .collect()
    }

    /// An exit point acting as a join, from `from` (one of its incoming transitions): one join per combination holding
    /// `from` (`exit_point_combinations`), each firing from the completion of any of its sources once all have
    /// completed. The combination's actions run in order, the owner is exited, then the point's own transitions are
    /// taken like a junction's. For the machine's own exit point, the machine is left before the actions.
    fn exit_point_join(&mut self, ep: usize, from: usize) -> Vec<CodeCandidate> {
        self.features.joins = true;
        let mut out = Vec::new();
        let checked = self.checked;
        for (i, combo) in checked.vertices[ep].joins.iter().enumerate() {
            if combo.contains(&from) {
                out.extend(self.exit_point_combination(ep, i, combo));
            }
        }
        out
    }

    /// The join of combination `i` of an exit point (`exit_point_join`).
    fn exit_point_combination(&mut self, ep: usize, i: usize, incoming: &[usize]) -> Vec<CodeCandidate> {
        let ev = self.ix.v(ep);
        let requires: Vec<Ref> = incoming.iter().map(|&t| self.state_ref(self.source(t))).collect();
        let names: Vec<&str> = requires.iter().map(|r| r.name.as_str()).collect();
        let label = format!("join {} -> {}", names.join(" + "), self.label(ep));
        let key = format!("join|{}|{i}", ev.id);
        let fireables = match self.fire_cache.get(&key) {
            Some(cached) => cached.clone(),
            None => {
                let owner = self.owner(ep);
                // A state's exit point: the incoming actions run, then the owner is exited (UML 14.2.3.4.6). The
                // machine's own: every state is exited, then the incoming actions run.
                let mut steps = Vec::new();
                if owner.is_none() {
                    for r in self.top_region_ids.clone() {
                        steps.push(self.exit_region_step(r));
                    }
                }
                for &t in incoming {
                    steps.extend(self.effect(t));
                }
                if let Some(o) = owner {
                    steps.push(self.exit_step(o));
                }
                let alts = match owner {
                    Some(_) => seq(one(steps), self.branches(ep)),
                    None => {
                        steps.push(Step::ExitMachine { point: ident(&ev.name, "exit") });
                        one(steps)
                    }
                };
                let source = requires[0].clone();
                let base = ident(&format!("join_{}", names.join("_")), "x");
                let count = alts.len();
                let mut list = Vec::new();
                for (i, a) in alts.into_iter().enumerate() {
                    let name =
                        self.transition_names.take(&if count > 1 { format!("{base}_{}", i + 1) } else { base.clone() });
                    let via = join_via(&[self.via_of(ep)], &a.via);
                    let index = self.transitions.len();
                    self.transitions.push(CodeTransition {
                        index,
                        id: ev.id.clone(),
                        name,
                        label: label.clone(),
                        via,
                        kind: "join",
                        source_index: source.index,
                        exits_index: -1,
                        source: source.clone(),
                        steps: a.steps,
                    });
                    list.push((index, a.guard));
                }
                self.fire_cache.insert(key, list.clone());
                list
            }
        };
        fireables
            .into_iter()
            .map(|(tr, guard)| CodeCandidate {
                transition: self.transitions[tr].name.clone(),
                transition_index: tr,
                guard,
                precondition: None,
                requires: requires.clone(),
                label: label.clone(),
            })
            .collect()
    }

    /// A join: fires from the completion of any source once all sources have completed.
    fn join(&mut self, j: usize) -> Vec<CodeCandidate> {
        self.features.joins = true;
        let jv = self.ix.v(j);
        let incoming = &self.checked.vertices[j].incoming;
        let sources: Vec<usize> = incoming.iter().map(|&t| self.source(t)).filter(|&s| self.is_state(s)).collect();
        let out = self.checked.vertices[j].next.first().copied();
        let requires: Vec<Ref> = sources.iter().map(|&s| self.state_ref(s)).collect();
        let names: Vec<&str> = requires.iter().map(|r| r.name.as_str()).collect();
        let label = match out {
            Some(o) => format!("join {} -> {}", names.join(" + "), self.label(self.target(o))),
            None => format!("join {}", names.join(" + ")),
        };
        let key = format!("join|{}", jv.id);
        let guard = out.and_then(|o| self.guard_of(o));
        let tr = match self.fire_cache.get(&key) {
            Some(cached) => cached[0].0,
            None => {
                let checked = self.checked;
                let route = &checked.vertices[j].route;
                let mut steps = self.exits(&route.exits);
                for &t in incoming {
                    steps.extend(self.effect(t));
                }
                if let Some(o) = out {
                    steps.extend(self.effect(o));
                }
                let alts = seq(one(steps), self.enters(&route.enters));
                let domain = route.domain.as_deref();
                let via = join_via(&[self.via_of(j)], &union_via(alts.iter().map(|a| &a.via)));
                let source = requires[0].clone();
                let name = self.transition_names.take(&ident(&format!("join_{}", names.join("_")), "x"));
                let steps = self.alts_to_steps(alts, &label, domain.unwrap_or(self.top_region_ids[0]));
                let index = self.transitions.len();
                self.transitions.push(CodeTransition {
                    index,
                    id: jv.id.clone(),
                    name,
                    label: label.clone(),
                    via,
                    kind: "join",
                    source_index: source.index,
                    exits_index: -1,
                    source,
                    steps,
                });
                self.fire_cache.insert(key, vec![(index, None)]);
                index
            }
        };
        vec![CodeCandidate {
            transition: self.transitions[tr].name.clone(),
            transition_index: tr,
            guard,
            precondition: None,
            requires,
            label,
        }]
    }

    // -------------------------------------------------------------- states and regions

    fn state(&mut self, v: usize, index: usize) -> CodeState {
        let vx = self.ix.v(v);
        let cv = &self.checked.vertices[v];
        let name = self.state_names[index].clone();
        let is_final = vx.vtype == VertexType::Final;
        let owner = self.ix.region_owner(&vx.parent).flatten();
        let regions: Vec<Ref> = vx.regions.iter().map(|r| self.region_ref(&r.id)).collect();
        let activities = if is_final {
            Vec::new()
        } else {
            // Listed twice, an activity is still started, stopped and awaited once.
            let mut seen = HashSet::new();
            let calls = self.calls(&cv.activities, SetKind::Activities);
            calls.into_iter().filter(|c| seen.insert(c.clone())).collect()
        };
        let timer_steps: Vec<CodeTimer> = self.timers.iter().filter(|t| t.state_index == index).cloned().collect();
        let timers = timer_steps.iter().map(|t| Ref { name: t.name.clone(), index: t.index }).collect();

        let mut entry: Vec<Step> =
            self.calls(&cv.entry, SetKind::Actions).into_iter().map(|action| Step::Call { action }).collect();
        entry.extend(activities.iter().map(|a| Step::StartActivity { activity: a.clone() }));
        entry.extend(timer_steps.iter().map(|t| Step::StartTimer {
            timer: t.name.clone(),
            timer_index: t.index,
            ms: t.ms,
        }));
        let mut exit = Vec::new();
        if vx.submachine.is_some() {
            exit.push(Step::StopSubmachine { state: name.clone(), state_index: index });
        }
        exit.extend(timer_steps.iter().map(|t| Step::CancelTimer { timer: t.name.clone(), timer_index: t.index }));
        exit.extend(activities.iter().rev().map(|a| Step::StopActivity { activity: a.clone() }));
        exit.extend(self.calls(&cv.exit, SetKind::Actions).into_iter().map(|action| Step::Call { action }));

        let deferred: Vec<Ref> = vx
            .deferrable
            .iter()
            .map(|d| {
                let e = self.event(js_trim(d), true, false);
                Ref { name: self.events[e].name.clone(), index: self.events[e].signal_index as usize }
            })
            .collect();
        if !deferred.is_empty() {
            self.features.deferral = true;
        }
        let invariant = if is_final { None } else { self.condition(&cv.invariant) };
        if invariant.is_some() {
            self.features.invariants = true;
        }

        // Transitions leaving the state.
        let mut handlers: Vec<CodeHandler> = Vec::new();
        let mut completion = Vec::new();
        // Transitions triggered by `all` (UML's AnyReceiveEvent): every event the others don't name.
        let mut any_receive = Vec::new();
        for &t in &cv.outgoing {
            let target = self.target(t);
            let triggers = &self.model.transitions[t].triggers;
            if triggers.is_empty() {
                if self.ix.v(target).vtype == VertexType::Join {
                    completion.extend(self.join(target));
                } else if !self.checked.vertices[target].joins.is_empty() {
                    completion.extend(self.exit_point_join(target, t));
                } else {
                    completion.extend(self.candidates(t, v, Vec::new(), None));
                }
                continue;
            }
            let cands = self.candidates(t, v, Vec::new(), None);
            for trig in triggers {
                if js_trim(trig) == expr::ANY_RECEIVE {
                    any_receive.extend(cands.iter().cloned());
                    continue;
                }
                let sig = self.signal_of(v, trig);
                let h = match handlers.iter().position(|x| x.signal == sig.name) {
                    Some(h) => h,
                    None => {
                        handlers.push(CodeHandler {
                            signal: sig.name.clone(),
                            signal_index: sig.index,
                            kind: sig.kind,
                            candidates: Vec::new(),
                            exhaustive: false,
                        });
                        handlers.len() - 1
                    }
                };
                handlers[h].candidates.extend(cands.iter().cloned());
            }
        }
        if !any_receive.is_empty() {
            // Events the state defers stay deferred: `all` names none of them.
            let deferred: Vec<&str> = vx.deferrable.iter().map(|d| js_trim(d)).collect();
            for e in &self.events {
                if handlers.iter().any(|h| h.signal == e.name) || deferred.contains(&e.name.as_str()) {
                    continue;
                }
                let sig = &self.signals[e.signal_index as usize];
                handlers.push(CodeHandler {
                    signal: sig.name.clone(),
                    signal_index: sig.index,
                    kind: sig.kind,
                    candidates: any_receive.clone(),
                    exhaustive: false,
                });
            }
        }
        for h in &mut handlers {
            h.exhaustive = h
                .candidates
                .last()
                .is_some_and(|l| l.guard.is_none() && l.precondition.is_none() && l.requires.is_empty());
        }

        // Submachine states: transitions leaving its exit point references.
        let mut exits = Vec::new();
        if vx.submachine.is_some() {
            for r in self.ix.connection_points(v) {
                let rv = self.ix.v(r);
                if rv.vtype != VertexType::ConnectionPointRef || rv.point_kind != PointKind::Exit {
                    continue;
                }
                let point = self.point_name(v, r, PointKind::Exit);
                // The guarded branches, then `else`, taken when none of their guards holds.
                let next = &self.checked.vertices[r].next;
                let (elses, guarded): (Vec<usize>, Vec<usize>) = next.iter().partition(|&&t| self.is_else(t));
                let mut others = Vec::new();
                for &t in &guarded {
                    others.extend(self.guard_of(t));
                }
                let mut candidates = Vec::new();
                for (t, is_else) in guarded.into_iter().map(|t| (t, false)).chain(elses.into_iter().map(|t| (t, true)))
                {
                    let prefix = vec![self.exit_step(v)];
                    let mut list = self.candidates(t, r, prefix, Some("exitPoint"));
                    if is_else {
                        let none = or(others.clone()).map(not);
                        for c in &mut list {
                            c.guard = and(none.clone(), c.guard.take());
                        }
                    }
                    candidates.extend(list);
                }
                exits.push(CodeExit { point, candidates });
            }
        }

        let kind = if is_final {
            "final"
        } else if vx.submachine.is_some() {
            "submachine"
        } else if !regions.is_empty() {
            "composite"
        } else {
            "simple"
        };
        let completes = match kind {
            "final" => "never",
            "submachine" => "submachine",
            "composite" => "regions",
            _ if !activities.is_empty() => "activities",
            _ => "immediate",
        };
        let parent = owner.map(|o| self.state_ref(o));
        let region = self.region_ref(&vx.parent);
        CodeState {
            index,
            id: vx.id.clone(),
            display_name: if !vx.name.is_empty() {
                vx.name.clone()
            } else if is_final {
                "final".to_string()
            } else {
                name.clone()
            },
            name,
            kind,
            is_final,
            region_index: region.index,
            region,
            parent_index: parent.as_ref().map_or(-1, |p| p.index as i64),
            parent,
            depth: self.ix.ancestors(v).len(),
            regions,
            entry,
            exit,
            activities,
            timers,
            deferred,
            invariant,
            stereotype: vx.stereotype.clone(),
            submachine: match &vx.submachine {
                Some(href) => {
                    let sub = self.options.submachines.get(href);
                    let terminates = sub.is_some_and(|s| s.features.terminate);
                    // A terminate inside the submachine terminates this machine (14.2.3.7).
                    self.features.terminate |= terminates;
                    Some(SubmachineRef {
                        machine: sub.map(|s| s.machine.name.clone()).unwrap_or_default(),
                        href: href.clone(),
                        terminates,
                    })
                }
                None => None,
            },
            completes,
            handlers,
            completion,
            exits,
        }
    }

    fn region(&mut self, index: usize) -> CodeRegion {
        let (id, name_attr, owner) = {
            let r = &self.region_list[index];
            (r.id, r.name, r.owner)
        };
        let out = self.ix.initial_of(id).and_then(|i| self.checked.vertices[i].next.first().copied());
        let owner = owner.map(|o| self.state_ref(o));
        let name = self.region_names[index].clone();
        let default_steps = match out {
            Some(out) => {
                let segment = self.segment(out);
                self.alts_to_steps(segment, &format!("initial of {name}"), id)
            }
            None => Vec::new(),
        };
        let states = self
            .state_list
            .iter()
            .enumerate()
            .filter(|&(_, &v)| self.ix.v(v).parent == id)
            .map(|(i, _)| Ref { name: self.state_names[i].clone(), index: i })
            .collect();
        CodeRegion {
            index,
            display_name: if name_attr.is_empty() { name.clone() } else { name_attr.to_string() },
            name,
            top: owner.is_none(),
            owner_index: owner.as_ref().map_or(-1, |o| o.index as i64),
            owner,
            states,
            default_steps,
        }
    }

    fn machine_points(&self, vtype: VertexType) -> Vec<usize> {
        (0..self.model.vertices.len())
            .filter(|&i| {
                let v = &self.model.vertices[i];
                v.vtype == vtype && self.top_region_ids.contains(&v.parent.as_str())
            })
            .collect()
    }

    fn entry_point(&mut self, v: usize) -> CodeEntryPoint {
        let vx = self.ix.v(v);
        let outs = &self.checked.vertices[v].outgoing;
        let checked = self.checked;
        let mut alts = one(Vec::new());
        for &t in outs {
            let ways = self.segment(t);
            alts = seq(alts, ways);
        }
        // The machine is not active yet: each transition enters only the top-level region holding its target; the others
        // start by default.
        let entered: HashSet<&str> =
            outs.iter().flat_map(|&t| checked.transitions[t].route.enters.iter().map(|(r, _)| r.as_str())).collect();
        let name = ident(&vx.name, "entry");
        let mut steps = self.alts_to_steps(alts, &format!("entry point {name}"), &vx.parent);
        for r in self.top_region_ids.clone() {
            if !entered.contains(r) {
                steps.push(self.enter_region_step(r));
            }
        }
        CodeEntryPoint { name, id: vx.id.clone(), steps }
    }
}

/// The id of the connection point named `name` of a submachine, or "" when it has none.
fn point_id(sub: &CodeModel, name: &str) -> String {
    sub.point_ids.get(name).cloned().unwrap_or_default()
}
