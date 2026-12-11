//! In-memory UML state machine model, as read from a `.fsm` file (see format.rs).
//!
//! The hierarchy is flat: every vertex points to its owner through `parent`,
//! which is either the id of a region of a composite state or, for connection
//! points, the id of the owning state.
//!
//! The first vertex is the machine's top state (`TOP`), a composite state named
//! as the machine, which holds everything else; it is alone in the outermost
//! region (`OUTSIDE`). Its entry and exit points are the machine's; a submachine
//! state that references this machine exposes them through `ConnectionPointRef`
//! vertices placed on its border.

use std::collections::HashMap;

/// The machine's top state, in `FsmModel::vertices`.
pub const TOP: usize = 0;

/// The id of the region around the machine, which holds its top state alone.
pub const OUTSIDE: &str = "";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexType {
    State,
    Final,
    Initial,
    ShallowHistory,
    DeepHistory,
    Choice,
    Junction,
    Fork,
    Join,
    EntryPoint,
    ExitPoint,
    Terminate,
    ConnectionPointRef,
    Comment,
}

impl VertexType {
    /// The name used in the file format and in messages (`shallowHistory`, `entryPoint`, ...).
    pub fn as_str(self) -> &'static str {
        match self {
            VertexType::State => "state",
            VertexType::Final => "final",
            VertexType::Initial => "initial",
            VertexType::ShallowHistory => "shallowHistory",
            VertexType::DeepHistory => "deepHistory",
            VertexType::Choice => "choice",
            VertexType::Junction => "junction",
            VertexType::Fork => "fork",
            VertexType::Join => "join",
            VertexType::EntryPoint => "entryPoint",
            VertexType::ExitPoint => "exitPoint",
            VertexType::Terminate => "terminate",
            VertexType::ConnectionPointRef => "connectionPointRef",
            VertexType::Comment => "comment",
        }
    }

    /// Pseudostate kinds of `uml:Pseudostate` (`kind` attribute).
    pub fn pseudostate(kind: &str) -> Option<VertexType> {
        Some(match kind {
            "initial" => VertexType::Initial,
            "deepHistory" => VertexType::DeepHistory,
            "shallowHistory" => VertexType::ShallowHistory,
            "join" => VertexType::Join,
            "fork" => VertexType::Fork,
            "junction" => VertexType::Junction,
            "choice" => VertexType::Choice,
            "entryPoint" => VertexType::EntryPoint,
            "exitPoint" => VertexType::ExitPoint,
            "terminate" => VertexType::Terminate,
            _ => return None,
        })
    }

    pub fn is_pseudostate(self) -> bool {
        matches!(
            self,
            VertexType::Initial
                | VertexType::ShallowHistory
                | VertexType::DeepHistory
                | VertexType::Choice
                | VertexType::Junction
                | VertexType::Fork
                | VertexType::Join
                | VertexType::EntryPoint
                | VertexType::ExitPoint
                | VertexType::Terminate
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointKind {
    Entry,
    Exit,
}

impl PointKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PointKind::Entry => "entry",
            PointKind::Exit => "exit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionKind {
    External,
    Internal,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineKind {
    Behavioral,
    Protocol,
}

impl MachineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MachineKind::Behavioral => "behavioral",
            MachineKind::Protocol => "protocol",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Region {
    /// Derived from the names (see format.rs).
    pub id: String,
    /// Empty for the only region of a state or of the machine, which has no name.
    pub name: String,
}

impl Region {
    pub fn new(id: &str, name: &str) -> Region {
        Region { id: id.to_string(), name: name.to_string() }
    }
}

/// A vertex. Texts are empty when absent.
#[derive(Debug, Clone)]
pub struct Vertex {
    /// Derived from the names (see format.rs).
    pub id: String,
    pub vtype: VertexType,
    /// Empty for initial and history pseudostates and connection point references, which have none.
    pub name: String,
    pub parent: String,
    pub regions: Vec<Region>,
    pub entry: String,
    pub exit: String,
    pub do_activity: String,
    pub deferrable: Vec<String>,
    pub invariant: String,
    /// Submachine state: the path of the referenced machine's file, relative to this one.
    pub submachine: Option<String>,
    pub stereotype: String,
    /// Connection point reference: the name of the entry/exit point in the submachine's file.
    pub point_ref: String,
    pub point_kind: PointKind,
    /// Comment: its text and what it is attached to (references, kept as the file writes them).
    pub text: String,
    pub anchors: Vec<String>,
}

impl Vertex {
    pub fn new(id: &str, vtype: VertexType, name: &str, parent: &str) -> Vertex {
        Vertex {
            id: id.to_string(),
            vtype,
            name: name.to_string(),
            parent: parent.to_string(),
            regions: Vec::new(),
            entry: String::new(),
            exit: String::new(),
            do_activity: String::new(),
            deferrable: Vec::new(),
            invariant: String::new(),
            submachine: None,
            stereotype: String::new(),
            point_ref: String::new(),
            point_kind: PointKind::Entry,
            text: String::new(),
            anchors: Vec::new(),
        }
    }
}

/// Starts the target of a transition whose reference names nothing: the reference follows (see `unresolved`).
pub const UNRESOLVED: char = '\u{e001}';

/// The reference of a target that names nothing (`Some("")` for an `initial` or `history` without `target`).
pub fn unresolved(target: &str) -> Option<&str> {
    target.strip_prefix(UNRESOLVED)
}

#[derive(Debug, Clone)]
pub struct Transition {
    /// Derived from its source (see format.rs).
    pub id: String,
    pub source: String,
    /// The target's id, or UNRESOLVED followed by a reference that names nothing. An internal transition's is its
    /// source.
    pub target: String,
    pub kind: TransitionKind,
    pub triggers: Vec<String>,
    pub guard: String,
    pub action: String,
    /// Protocol state machines only.
    pub precondition: String,
    pub postcondition: String,
}

impl Transition {
    pub fn new(id: &str, source: &str, target: &str, kind: TransitionKind) -> Transition {
        Transition {
            id: id.to_string(),
            source: source.to_string(),
            target: target.to_string(),
            kind,
            triggers: Vec::new(),
            guard: String::new(),
            action: String::new(),
            precondition: String::new(),
            postcondition: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FsmModel {
    pub kind: MachineKind,
    /// The name of the classifier the machine belongs to ('' when none).
    pub context: String,
    pub documentation: String,
    /// The top state first (`TOP`).
    pub vertices: Vec<Vertex>,
    pub transitions: Vec<Transition>,
}

impl FsmModel {
    /// The machine's top state.
    pub fn top(&self) -> &Vertex {
        &self.vertices[TOP]
    }

    /// The machine's name: its top state's.
    pub fn name(&self) -> &str {
        &self.top().name
    }
}

/// An entry or exit point of a machine, as seen by the machines using it as a submachine.
#[derive(Debug, Clone)]
pub struct ConnectionPointInfo {
    /// Its name, which the machines using it refer to it by.
    pub id: String,
    pub name: String,
    pub kind: PointKind,
}

/// The machine's entry and exit points: its top state's.
pub fn machine_connection_points(model: &FsmModel) -> Vec<ConnectionPointInfo> {
    model
        .vertices
        .iter()
        .filter(|v| matches!(v.vtype, VertexType::EntryPoint | VertexType::ExitPoint) && v.parent == model.top().id)
        .map(|v| ConnectionPointInfo {
            id: v.name.clone(),
            name: v.name.clone(),
            kind: if v.vtype == VertexType::EntryPoint { PointKind::Entry } else { PointKind::Exit },
        })
        .collect()
}

/// Whether the machine can be started by default: every region of its top state holding states has an initial
/// pseudostate. A machine that can't is entered through its entry points only.
pub fn has_default_entry(model: &FsmModel) -> bool {
    model.top().regions.iter().all(|r| {
        model.vertices.iter().any(|v| v.parent == r.id && v.vtype == VertexType::Initial)
            || !model
                .vertices
                .iter()
                .any(|v| v.parent == r.id && matches!(v.vtype, VertexType::State | VertexType::Final))
    })
}

/// What is known about a machine referenced by submachine states.
#[derive(Debug, Clone, Default)]
pub struct SubmachineInfo {
    pub found: bool,
    pub name: String,
    pub points: Vec<ConnectionPointInfo>,
    /// It can be started by default (`has_default_entry`).
    pub default_entry: bool,
    /// What entering it leads to at once, without waiting for an event (`validation::at_once`).
    pub at_once: MachineAtOnce,
    /// It uses, directly or through other machines, the machine referencing it: a submachine that would contain
    /// itself.
    pub recursive: bool,
}

/// What entering a machine leads to at once, through completion transitions alone, without waiting for an event.
#[derive(Debug, Clone, Default)]
pub struct AtOnce {
    /// It may finish: every region of its top state reaches a final state.
    pub finishes: bool,
    /// The names of its exit points it may leave through.
    pub exits: Vec<String>,
}

/// `AtOnce` for a machine entered by default, and through each of its entry points (by name).
#[derive(Debug, Clone, Default)]
pub struct MachineAtOnce {
    pub default: AtOnce,
    pub points: HashMap<String, AtOnce>,
}

/// Tree navigation over the flat model. Vertices are designated by their index in `model.vertices`.
pub struct ModelIndex<'a> {
    pub model: &'a FsmModel,
    /// Vertex id → index (the last vertex with that id).
    vertices: HashMap<&'a str, usize>,
    /// Region id → owning state (None for `OUTSIDE`).
    region_owner: HashMap<&'a str, Option<usize>>,
}

impl<'a> ModelIndex<'a> {
    pub fn new(model: &'a FsmModel) -> ModelIndex<'a> {
        let mut region_owner = HashMap::from([(OUTSIDE, None)]);
        let mut vertices = HashMap::new();
        for (i, v) in model.vertices.iter().enumerate() {
            vertices.insert(v.id.as_str(), i);
            for r in &v.regions {
                region_owner.insert(r.id.as_str(), Some(i));
            }
        }
        ModelIndex { model, vertices, region_owner }
    }

    pub fn v(&self, i: usize) -> &'a Vertex {
        &self.model.vertices[i]
    }

    pub fn vertex(&self, id: &str) -> Option<usize> {
        self.vertices.get(id).copied()
    }

    pub fn has_vertex(&self, id: &str) -> bool {
        self.vertices.contains_key(id)
    }

    /// Whether `id` is a known region; `Some(owner)` then, the owner being None for `OUTSIDE`.
    pub fn region_owner(&self, id: &str) -> Option<Option<usize>> {
        self.region_owner.get(id).copied()
    }

    pub fn children_of(&self, id: &str) -> Vec<usize> {
        (0..self.model.vertices.len()).filter(|&i| self.model.vertices[i].parent == id).collect()
    }

    pub fn connection_points(&self, state: usize) -> Vec<usize> {
        let id = &self.model.vertices[state].id;
        (0..self.model.vertices.len())
            .filter(|&i| {
                let v = &self.model.vertices[i];
                &v.parent == id
                    && matches!(
                        v.vtype,
                        VertexType::EntryPoint | VertexType::ExitPoint | VertexType::ConnectionPointRef
                    )
            })
            .collect()
    }

    pub fn outgoing(&self, id: &str) -> Vec<&'a Transition> {
        self.model.transitions.iter().filter(|t| t.source == id).collect()
    }

    pub fn incoming(&self, id: &str) -> Vec<&'a Transition> {
        self.model.transitions.iter().filter(|t| t.target == id).collect()
    }

    /// Vertices on the border of a state (entry/exit points and connection point references).
    pub fn is_border(&self, v: usize) -> bool {
        let v = &self.model.vertices[v];
        v.vtype == VertexType::ConnectionPointRef
            || (matches!(v.vtype, VertexType::EntryPoint | VertexType::ExitPoint) && self.has_vertex(&v.parent))
    }

    /// The state that directly contains `v` (through a region, or as a connection point).
    pub fn owner_state(&self, v: usize) -> Option<usize> {
        if self.is_border(v) {
            return self.vertex(&self.model.vertices[v].parent);
        }
        self.region_owner(&self.model.vertices[v].parent).flatten()
    }

    /// Enclosing states, innermost first.
    pub fn ancestors(&self, v: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut seen = vec![self.model.vertices[v].id.as_str()];
        let mut o = self.owner_state(v);
        while let Some(x) = o {
            let id = self.model.vertices[x].id.as_str();
            if seen.contains(&id) {
                break;
            }
            seen.push(id);
            out.push(x);
            o = self.owner_state(x);
        }
        out
    }

    /// The region of state `owner` holding vertex `v`, itself or through the states around it.
    pub fn region_within(&self, v: usize, owner: usize) -> Option<&'a str> {
        std::iter::once(v).chain(self.ancestors(v)).find_map(|w| {
            let parent = self.model.vertices[w].parent.as_str();
            (self.region_owner(parent) == Some(Some(owner))).then_some(parent)
        })
    }

    /// Whether `v` is one of the machine's own entry and exit points, on the border of its top state.
    pub fn is_machine_point(&self, v: usize) -> bool {
        let v = &self.model.vertices[v];
        matches!(v.vtype, VertexType::EntryPoint | VertexType::ExitPoint) && v.parent == self.model.top().id
    }

    pub fn is_inside(&self, v: usize, state_id: &str) -> bool {
        self.ancestors(v).iter().any(|&a| self.model.vertices[a].id == state_id)
    }

    /// The condition that selects transition `t`: its guard, except in a protocol machine, where a transition leaving
    /// anything but a state (a choice's branch, a junction's) is selected by its precondition, a protocol transition's
    /// guard, and so is a completion transition or one taken on time events only: they behave as in a behavioral
    /// machine, and are never a violation. A protocol transition leaving a state on an event has its precondition
    /// checked instead (a protocol violation).
    pub fn selector<'t>(&self, t: &'t Transition) -> &'t str {
        if self.selected_by_precondition(t) { &t.precondition } else { &t.guard }
    }

    /// Whether `t` is selected by its precondition (see `selector`).
    pub fn selected_by_precondition(&self, t: &Transition) -> bool {
        self.model.kind == MachineKind::Protocol
            && (!self.vertex(&t.source).is_some_and(|s| self.v(s).vtype == VertexType::State)
                || t.triggers.iter().all(|x| crate::expressions::time_trigger_ms(js_trim(x)).is_some()))
    }

    pub fn initial_of(&self, region: &str) -> Option<usize> {
        self.model.vertices.iter().position(|v| v.parent == region && v.vtype == VertexType::Initial)
    }
}

/// JavaScript's white space (`\s`, `trim()`): Unicode white space but U+0085, and the byte order mark.
pub fn js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// `String.prototype.trim()`.
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(js_space)
}
