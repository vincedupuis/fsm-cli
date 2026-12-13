//! Random state machines from a seed, for `tests/behaviour.rs`: behavioral or protocol, some with submachine states
//! (the submachine itself sometimes using a third machine, of either kind), some with their own entry and exit points,
//! with composite states of up to three regions, pseudostates of every kind, forks and joins into some or all regions
//! at any depth, guards, effects, several triggers, deferred events, time events of several durations, do activities
//! (on submachine states too), internal and local transitions, and exit points and exit references going back into
//! their own state. Many break the validator's rules: the tests keep the ones it accepts.

use std::collections::{BTreeSet, HashMap};

pub const EVENTS: [&str; 4] = ["e0", "e1", "e2", "e3"];
const CONDITIONS: [&str; 3] = ["g0", "g1", "g2"];
const ACTIONS: [&str; 4] = ["a0", "a1", "a2", "a3"];
const ACTIVITIES: [&str; 2] = ["w0", "w1"];
const TIMES: [&str; 3] = ["after(10ms)", "after(20ms)", "after(1s)"];

/// mulberry32: a small seeded generator, the same machines on every computer.
pub struct Random(u32);

impl Random {
    pub fn new(seed: u32) -> Random {
        Random(seed)
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    fn chance(&mut self, p: f64) -> bool {
        self.next() < p
    }

    fn int(&mut self, n: usize) -> usize {
        (self.next() * n as f64) as usize
    }

    /// An item of `list`, or None when it is empty.
    fn pick_from<T: Clone>(&mut self, list: &[T]) -> Option<T> {
        let i = (self.next() * list.len() as f64) as usize;
        list.get(i).cloned()
    }

    fn pick<T: Clone>(&mut self, list: &[T]) -> T {
        self.pick_from(list).expect("a pick from an empty list")
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    State,
    Final,
    Choice,
    Junction,
    Terminate,
    Fork,
    Join,
    ShallowHistory,
    DeepHistory,
    /// An entry or exit point of a state or of the machine, or a submachine state's reference to its machine's.
    EntryPoint,
    ExitPoint,
}

struct Vertex {
    name: String,
    kind: Kind,
    /// The region holding it; for a point, its state (None: the machine's).
    region: usize,
    owner: Option<usize>,
    entry: Option<String>,
    exit: Option<String>,
    activity: Option<String>,
    defer: Option<String>,
    invariant: Option<String>,
    submachine: Option<String>,
    regions: Vec<usize>,
}

struct Region {
    name: Option<String>,
    /// The state it belongs to, None for the machine's.
    owner: Option<usize>,
    depth: usize,
    states: Vec<usize>,
    /// Its states and pseudostates, forks and joins aside.
    vertices: Vec<usize>,
    initial: Option<usize>,
}

#[derive(Default)]
struct Transition {
    source: usize,
    target: Option<usize>,
    kind: &'static str,
    triggers: Vec<String>,
    guard: Option<String>,
    action: Option<String>,
    precondition: Option<String>,
    postcondition: Option<String>,
}

struct Options {
    protocol: bool,
    /// The depth of composite states.
    depth: usize,
    /// The machine's own entry and exit points, `p_in` and `p_out`.
    points: bool,
    /// A machine whose points are `p_in` and `p_out`, for submachine states.
    submachine: Option<String>,
}

struct Builder<'r> {
    r: &'r mut Random,
    o: Options,
    vertices: Vec<Vertex>,
    regions: Vec<Region>,
    /// The regions in the order they were filled: a region, then the regions inside its states.
    order: Vec<usize>,
    transitions: Vec<Transition>,
    /// The composite states, in the order they were made.
    composites: Vec<usize>,
    /// The machine's own points.
    points: Vec<usize>,
    n: usize,
    counters: HashMap<&'static str, usize>,
}

impl Builder<'_> {
    fn vertex(&mut self, name: String, kind: Kind, region: usize, owner: Option<usize>) -> usize {
        self.vertices.push(Vertex {
            name,
            kind,
            region,
            owner,
            entry: None,
            exit: None,
            activity: None,
            defer: None,
            invariant: None,
            submachine: None,
            regions: Vec::new(),
        });
        self.vertices.len() - 1
    }

    /// A pseudostate of `region`, with a generated name (`choice1*`), as a writer names unnamed ones.
    fn pseudostate(&mut self, kind: Kind, region: usize) -> usize {
        let word = match kind {
            Kind::Final => "final",
            Kind::Choice => "choice",
            Kind::Junction => "junction",
            Kind::Terminate => "terminate",
            Kind::Fork => "fork",
            Kind::Join => "join",
            Kind::ShallowHistory => "history",
            _ => "deepHistory",
        };
        let count = self.counters.entry(word).or_insert(0);
        *count += 1;
        let name = format!("{word}{count}*");
        self.vertex(name, kind, region, None)
    }

    fn t(&mut self, source: usize, target: usize, mut t: Transition) {
        t.source = source;
        t.target = Some(target);
        if t.kind.is_empty() {
            t.kind = if self.vertices[source].kind == Kind::EntryPoint { "local" } else { "external" };
        }
        self.transitions.push(t);
    }

    fn action(&mut self) -> String {
        format!("{}()", self.r.pick(&ACTIONS))
    }

    /// A transition's effect: none in a protocol machine.
    fn effect(&mut self, p: f64) -> Option<String> {
        (!self.o.protocol && self.r.chance(p)).then(|| self.action())
    }

    fn condition(&mut self) -> String {
        let states: Vec<String> = self
            .vertices
            .iter()
            .filter(|v| v.kind == Kind::State && v.owner.is_none())
            .map(|v| v.name.clone())
            .collect();
        let call = if self.r.chance(0.2) && !states.is_empty() {
            format!("in({})", self.r.pick(&states))
        } else {
            format!("{}()", self.r.pick(&CONDITIONS))
        };
        if self.r.chance(0.3) { format!("!{call}") } else { call }
    }

    /// A guard, or a precondition in a protocol machine.
    fn guard(&mut self, t: &mut Transition, text: Option<&str>) {
        let text = text.map_or_else(|| self.condition(), str::to_string);
        if self.o.protocol {
            t.precondition = Some(text);
        } else {
            t.guard = Some(text);
        }
    }

    fn fill(&mut self, region: usize) {
        self.order.push(region);
        let count = 1 + self.r.int(3);
        for _ in 0..count {
            self.n += 1;
            let (mut entry, mut exit, mut activity, mut invariant) = (None, None, None, None);
            if !self.o.protocol {
                if self.r.chance(0.3) {
                    entry = Some(self.action());
                }
                if self.r.chance(0.3) {
                    exit = Some(self.action());
                }
                if self.r.chance(0.15) {
                    activity = Some(format!("{}()", self.r.pick(&ACTIVITIES)));
                }
            } else if self.r.chance(0.15) {
                invariant = Some(self.condition());
            }
            let defer = self.r.chance(0.1).then(|| self.r.pick(&EVENTS).to_string());
            let s = self.vertex(format!("S{}", self.n), Kind::State, region, None);
            let v = &mut self.vertices[s];
            (v.entry, v.exit, v.activity, v.invariant, v.defer) = (entry, exit, activity, invariant, defer);
            let composite = self.regions[region].depth < self.o.depth && self.r.chance(0.3);
            let count = if !composite {
                0
            } else if self.r.chance(0.35) {
                if self.r.chance(0.3) { 3 } else { 2 }
            } else {
                1
            };
            self.regions[region].states.push(s);
            self.regions[region].vertices.push(s);
            if composite {
                let depth = self.regions[region].depth + 1;
                let inner: Vec<usize> = (0..count)
                    .map(|k| {
                        self.regions.push(Region {
                            name: (count > 1).then(|| format!("S{}_r{k}", self.n)),
                            owner: Some(s),
                            depth,
                            states: Vec::new(),
                            vertices: Vec::new(),
                            initial: None,
                        });
                        self.regions.len() - 1
                    })
                    .collect();
                self.vertices[s].regions = inner.clone();
                self.composites.push(s);
                for g in inner {
                    self.fill(g);
                }
            }
        }
        for (kind, p) in [(Kind::Final, 0.35), (Kind::Choice, 0.2), (Kind::Junction, 0.15), (Kind::Terminate, 0.04)] {
            if self.r.chance(p) {
                let v = self.pseudostate(kind, region);
                self.regions[region].vertices.push(v);
            }
        }
        if self.regions[region].owner.is_some() && !self.o.protocol {
            let kind = if self.r.chance(0.5) { Kind::ShallowHistory } else { Kind::DeepHistory };
            if self.r.chance(0.2) {
                let v = self.pseudostate(kind, region);
                self.regions[region].vertices.push(v);
            }
        }
        let states = self.regions[region].states.clone();
        self.regions[region].initial = Some(self.r.pick(&states));
    }

    /// The regions holding a vertex, innermost first.
    fn chain(&self, v: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut g = Some(self.vertices[v].region);
        while let Some(x) = g {
            out.push(x);
            g = self.regions[x].owner.map(|o| self.vertices[o].region);
        }
        out
    }

    /// Whether a and b are in different regions of one state (a transition can't go between them).
    fn across(&self, a: usize, b: usize) -> bool {
        let cb = self.chain(b);
        self.chain(a).iter().any(|&ga| {
            self.regions[ga].owner.is_some()
                && cb.iter().any(|&gb| self.regions[gb].owner == self.regions[ga].owner && gb != ga)
        })
    }

    fn all_states(&self) -> Vec<usize> {
        self.order.iter().flat_map(|&g| self.regions[g].states.iter().copied()).collect()
    }

    fn near(&mut self, from: usize) -> usize {
        let region = self.vertices[from].region;
        if self.r.chance(0.25) {
            let far: Vec<usize> = self.all_states().into_iter().filter(|&s| !self.across(from, s)).collect();
            if !far.is_empty() {
                return self.r.pick(&far);
            }
        }
        let mut choices = Vec::new();
        for v in self.regions[region].vertices.clone() {
            if !matches!(self.vertices[v].kind, Kind::ShallowHistory | Kind::DeepHistory) || self.r.chance(0.5) {
                choices.push(v);
            }
        }
        self.r.pick(&choices)
    }

    /// Whether region g is inside `state`, at any depth.
    fn inside(&self, g: usize, state: usize) -> bool {
        let mut x = Some(g);
        while let Some(r) = x {
            match self.regions[r].owner {
                Some(o) if o == state => return true,
                Some(o) => x = Some(self.vertices[o].region),
                None => return false,
            }
        }
        false
    }

    /// The states of g, at any depth.
    fn within(&self, g: usize) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|&x| x == g || self.regions[x].owner.is_some_and(|o| self.chain(o).contains(&g)))
            .flat_map(|x| self.regions[x].states.clone())
            .collect()
    }

    /// Two regions or more of the composite state c.
    fn some(&mut self, c: usize) -> Vec<usize> {
        let all = self.vertices[c].regions.clone();
        let list: Vec<usize> = all.iter().copied().filter(|_| self.r.chance(0.8)).collect();
        if list.len() >= 2 { list } else { all }
    }

    fn event(&mut self) -> Vec<String> {
        vec![self.r.pick(&EVENTS).to_string()]
    }

    fn build(&mut self) {
        self.regions.push(Region {
            name: None,
            owner: None,
            depth: 0,
            states: Vec::new(),
            vertices: Vec::new(),
            initial: None,
        });
        self.fill(0);
        let all_states = self.all_states();

        // Entry and exit points of composite states; an exit point may go back into its own state, or to its entry
        // point.
        for c in self.composites.clone() {
            let parent = self.vertices[c].region;
            let mut ep = None;
            if self.r.chance(0.2) {
                self.n += 1;
                let p = self.vertex(format!("in{}", self.n), Kind::EntryPoint, parent, Some(c));
                ep = Some(p);
                for g in self.vertices[c].regions.clone() {
                    if self.r.chance(0.8) {
                        let target = self.r.pick(&self.regions[g].states.clone());
                        let action = self.effect(0.3);
                        self.t(p, target, Transition { action, ..Default::default() });
                    }
                }
                let mut sources: Vec<usize> = self.regions[parent].states.iter().copied().filter(|&s| s != c).collect();
                for &s in &all_states {
                    if self.r.chance(0.1) {
                        sources.push(s);
                    }
                }
                if let Some(source) = self.r.pick_from(&sources) {
                    let triggers = self.event();
                    self.t(source, p, Transition { triggers, ..Default::default() });
                }
            }
            if self.r.chance(0.2) {
                self.n += 1;
                let xp = self.vertex(format!("out{}", self.n), Kind::ExitPoint, parent, Some(c));
                let inner = self.r.pick(&self.vertices[c].regions.clone());
                let source = self.r.pick(&self.regions[inner].states.clone());
                let triggers = if self.r.chance(0.7) { self.event() } else { Vec::new() };
                self.t(source, xp, Transition { triggers, ..Default::default() });
                let target = match ep {
                    Some(p) if self.r.chance(0.5) => p,
                    _ => self.r.pick(&self.regions[parent].states.clone()),
                };
                let action = self.effect(0.3);
                self.t(xp, target, Transition { action, ..Default::default() });
            }
        }

        // Forks and joins into and out of orthogonal states: some or all of their regions, a state at any depth in
        // each.
        for c in self.composites.clone() {
            if self.vertices[c].regions.len() < 2 {
                continue;
            }
            let parent = self.vertices[c].region;
            let others: Vec<usize> = self.regions[parent].states.iter().copied().filter(|&s| s != c).collect();
            if !others.is_empty() && self.r.chance(0.3) {
                let fork = self.pseudostate(Kind::Fork, parent);
                let source = self.r.pick(&others);
                let triggers = self.event();
                self.t(source, fork, Transition { triggers, ..Default::default() });
                for g in self.some(c) {
                    let list = if self.r.chance(0.7) { self.regions[g].states.clone() } else { self.within(g) };
                    let target = self.r.pick(&list);
                    let action = self.effect(0.3);
                    self.t(fork, target, Transition { action, ..Default::default() });
                }
            }
            if !others.is_empty() && self.r.chance(0.3) {
                let join = self.pseudostate(Kind::Join, parent);
                for g in self.some(c) {
                    let list = if self.r.chance(0.7) { self.regions[g].states.clone() } else { self.within(g) };
                    let source = self.r.pick(&list);
                    self.t(source, join, Transition::default());
                }
                let target = self.r.pick(&others);
                self.t(join, target, Transition::default());
            }
        }

        // Local transitions of composite states, to a state they contain, at any depth.
        for c in self.composites.clone() {
            let p = if self.vertices[c].regions.len() > 1 { 0.6 } else { 0.4 };
            if !self.r.chance(p) {
                continue;
            }
            let targets: Vec<usize> = self
                .order
                .iter()
                .copied()
                .filter(|&g| self.inside(g, c))
                .flat_map(|g| self.regions[g].states.clone())
                .collect();
            let target = self.r.pick(&targets);
            let mut t = Transition { triggers: self.event(), kind: "local", ..Default::default() };
            if self.r.chance(0.3) {
                self.guard(&mut t, None);
            }
            t.action = self.effect(0.3);
            self.t(c, target, t);
        }

        // The machine's own entry and exit points, for the machines using it as a submachine.
        if self.o.points {
            let ep = self.vertex("p_in".to_string(), Kind::EntryPoint, 0, None);
            self.points.push(ep);
            let target = self.r.pick(&self.regions[0].states.clone());
            let action = self.effect(0.3);
            self.t(ep, target, Transition { action, ..Default::default() });
            let xp = self.vertex("p_out".to_string(), Kind::ExitPoint, 0, None);
            self.points.push(xp);
            let source = self.r.pick(&all_states);
            let triggers = if self.r.chance(0.6) { self.event() } else { Vec::new() };
            self.t(source, xp, Transition { triggers, ..Default::default() });
        }

        // Submachine states, in any region, entered by default or through p_in, left through p_out (or back in
        // through p_in) or by their own transitions.
        if let Some(sub) = self.o.submachine.clone() {
            for &s in &all_states {
                let p = if self.vertices[s].region == 0 { 0.4 } else { 0.2 };
                if !self.vertices[s].regions.is_empty() || !self.r.chance(p) {
                    continue;
                }
                self.vertices[s].submachine = Some(format!("{sub}.fsm"));
                if !self.o.protocol && self.r.chance(0.3) {
                    self.vertices[s].activity = Some(format!("{}()", self.r.pick(&ACTIVITIES)));
                }
                let region = self.vertices[s].region;
                let siblings = self.regions[region].states.clone();
                let others: Vec<usize> = siblings.iter().copied().filter(|&x| x != s).collect();
                let mut entry = None;
                if !others.is_empty() && self.r.chance(0.6) {
                    let p = self.vertex("p_in".to_string(), Kind::EntryPoint, region, Some(s));
                    entry = Some(p);
                    let source = self.r.pick(&others);
                    let triggers = self.event();
                    self.t(source, p, Transition { triggers, ..Default::default() });
                }
                if self.r.chance(0.7) {
                    let p = self.vertex("p_out".to_string(), Kind::ExitPoint, region, Some(s));
                    let target = match entry {
                        Some(e) if self.r.chance(0.5) => e,
                        _ => self.r.pick(&siblings),
                    };
                    let action = self.effect(0.3);
                    self.t(p, target, Transition { action, ..Default::default() });
                }
            }
        }

        // Transitions of the states; a second one on the same trigger gets a guard.
        for &s in &all_states {
            let mut unguarded: BTreeSet<String> = BTreeSet::new();
            for _ in 0..self.r.int(4) {
                let time = self.r.pick(&TIMES);
                let mut list: Vec<&str> = EVENTS.iter().chain(EVENTS.iter()).copied().collect();
                list.extend([time, "all", "", ""]);
                let trigger = self.r.pick(&list);
                let triggers: Vec<String> = if trigger.is_empty() {
                    Vec::new()
                } else if EVENTS.contains(&trigger) && self.r.chance(0.15) {
                    let others: Vec<&str> = EVENTS.iter().copied().filter(|&e| e != trigger).collect();
                    vec![trigger.to_string(), self.r.pick(&others).to_string()]
                } else {
                    vec![trigger.to_string()]
                };
                let keys = if triggers.is_empty() { vec![String::new()] } else { triggers.clone() };
                let guarded = keys.iter().any(|k| unguarded.contains(k)) || self.r.chance(0.3);
                if !guarded {
                    unguarded.extend(keys);
                }
                let mut t = Transition { triggers, ..Default::default() };
                if guarded {
                    self.guard(&mut t, None);
                }
                t.action = self.effect(0.3);
                if self.o.protocol && self.r.chance(0.2) {
                    t.postcondition = Some(self.condition());
                }
                if !trigger.is_empty() && trigger != "all" && self.r.chance(0.1) {
                    t.source = s;
                    t.kind = "internal";
                    self.transitions.push(t);
                    continue;
                }
                let target = self.near(s);
                self.t(s, target, t);
            }
        }

        // Branches of the choices and junctions, the default transitions of the histories.
        for g in self.order.clone() {
            for v in self.regions[g].vertices.clone() {
                match self.vertices[v].kind {
                    Kind::Choice | Kind::Junction => {
                        for _ in 0..1 + self.r.int(2) {
                            let target = self.near(v);
                            let mut t = Transition::default();
                            self.guard(&mut t, None);
                            t.action = self.effect(0.3);
                            self.t(v, target, t);
                        }
                        if self.vertices[v].kind == Kind::Choice || self.r.chance(0.6) {
                            let target = self.near(v);
                            let mut t = Transition::default();
                            self.guard(&mut t, Some("else"));
                            self.t(v, target, t);
                        }
                    }
                    Kind::ShallowHistory | Kind::DeepHistory if self.r.chance(0.5) => {
                        let target = self.r.pick(&self.regions[g].states.clone());
                        self.t(v, target, Transition::default());
                    }
                    _ => {}
                }
            }
        }
    }

    /// How a target is written: a name, `<state>.<point>`, `<machine>.<point>`, `<owner>.history`.
    fn reference(&self, v: usize, machine: &str) -> String {
        let x = &self.vertices[v];
        match x.kind {
            Kind::EntryPoint | Kind::ExitPoint => {
                let owner = x.owner.map_or(machine, |o| self.vertices[o].name.as_str());
                format!("{owner}.{}", x.name)
            }
            Kind::ShallowHistory | Kind::DeepHistory => {
                let g = &self.regions[x.region];
                let owner = g.name.clone().unwrap_or_else(|| self.vertices[g.owner.unwrap()].name.clone());
                let field = if x.kind == Kind::ShallowHistory { "history" } else { "deepHistory" };
                format!("{owner}.{field}")
            }
            _ => x.name.clone(),
        }
    }

    fn transitions_of(&self, v: usize, machine: &str) -> Vec<String> {
        self.transitions
            .iter()
            .filter(|t| t.source == v)
            .map(|t| {
                let mut fields = vec![("type", json(t.kind))];
                if !t.triggers.is_empty() {
                    fields.push(("trigger", json(&t.triggers.join(", "))));
                }
                for (key, value) in [
                    ("guard", &t.guard),
                    ("action", &t.action),
                    ("precondition", &t.precondition),
                    ("postcondition", &t.postcondition),
                ] {
                    if let Some(text) = value {
                        fields.push((key, json(text)));
                    }
                }
                if let Some(target) = t.target {
                    fields.push(("target", json(&self.reference(target, machine))));
                }
                object(&fields)
            })
            .collect()
    }

    /// The region fields of g: initial, history, elements.
    fn region_fields(&self, g: usize, machine: &str) -> Vec<(&'static str, String)> {
        let region = &self.regions[g];
        let mut fields = Vec::new();
        if let Some(target) = region.initial {
            fields.push(("initial", object(&[("target", json(&self.reference(target, machine)))])));
        }
        for &v in &region.vertices {
            let x = &self.vertices[v];
            if matches!(x.kind, Kind::ShallowHistory | Kind::DeepHistory) {
                let target = self.transitions.iter().find(|t| t.source == v).and_then(|t| t.target);
                let body = target
                    .map_or_else(|| "{}".to_string(), |t| object(&[("target", json(&self.reference(t, machine)))]));
                fields.push((if x.kind == Kind::ShallowHistory { "history" } else { "deepHistory" }, body));
            }
        }
        let elements: Vec<String> = (0..self.vertices.len())
            .filter(|&v| {
                let x = &self.vertices[v];
                x.region == g
                    && x.owner.is_none()
                    && !matches!(x.kind, Kind::ShallowHistory | Kind::DeepHistory | Kind::EntryPoint | Kind::ExitPoint)
            })
            .map(|v| self.element(v, machine))
            .collect();
        fields.push(("elements", list(&elements)));
        fields
    }

    fn element(&self, v: usize, machine: &str) -> String {
        let x = &self.vertices[v];
        let kind = match x.kind {
            Kind::State => "state",
            Kind::Final => "final",
            Kind::Choice => "choice",
            Kind::Junction => "junction",
            Kind::Terminate => "terminate",
            Kind::Fork => "fork",
            _ => "join",
        };
        let mut fields = vec![("name", json(&x.name)), ("type", json(kind))];
        for (key, value) in [
            ("submachine", &x.submachine),
            ("entry", &x.entry),
            ("do", &x.activity),
            ("exit", &x.exit),
            ("defer", &x.defer),
            ("invariant", &x.invariant),
        ] {
            if let Some(text) = value {
                fields.push((key, json(text)));
            }
        }
        let transitions = self.transitions_of(v, machine);
        if !transitions.is_empty() {
            fields.push(("transitions", list(&transitions)));
        }
        let points = self.points_of(Some(v), machine);
        if !points.is_empty() {
            fields.push(("points", list(&points)));
        }
        match x.regions.as_slice() {
            [] => {}
            [g] => fields.extend(self.region_fields(*g, machine)),
            many => {
                let regions: Vec<String> = many
                    .iter()
                    .map(|&g| {
                        let mut f = vec![("name", json(self.regions[g].name.as_deref().unwrap()))];
                        f.extend(self.region_fields(g, machine));
                        object(&f)
                    })
                    .collect();
                fields.push(("regions", list(&regions)));
            }
        }
        object(&fields)
    }

    /// The points of a state (None: the machine's own).
    fn points_of(&self, owner: Option<usize>, machine: &str) -> Vec<String> {
        (0..self.vertices.len())
            .filter(|&v| {
                let x = &self.vertices[v];
                matches!(x.kind, Kind::EntryPoint | Kind::ExitPoint)
                    && x.owner == owner
                    && (owner.is_some() || self.points.contains(&v))
            })
            .map(|v| {
                let x = &self.vertices[v];
                let kind = if x.kind == Kind::EntryPoint { "entryPoint" } else { "exitPoint" };
                let mut fields = vec![("name", json(&x.name)), ("type", json(kind))];
                let transitions = self.transitions_of(v, machine);
                if !transitions.is_empty() {
                    fields.push(("transitions", list(&transitions)));
                }
                object(&fields)
            })
            .collect()
    }

    fn file(&self, name: &str) -> String {
        let mut fields = vec![
            ("version", "1".to_string()),
            ("name", json(name)),
            ("type", json(if self.o.protocol { "protocol" } else { "behavioral" })),
        ];
        if self.o.protocol {
            fields.push(("context", json("Ctx")));
        }
        let points = self.points_of(None, name);
        if !points.is_empty() {
            fields.push(("points", list(&points)));
        }
        fields.extend(self.region_fields(0, name));
        object(&fields) + "\n"
    }
}

fn json(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

fn object(fields: &[(&str, String)]) -> String {
    let inner: Vec<String> = fields.iter().map(|(k, v)| format!("{}: {v}", json(k))).collect();
    format!("{{ {} }}", inner.join(", "))
}

fn list(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

/// A random machine, as the text of its `.fsm` file.
fn machine(r: &mut Random, name: &str, o: Options) -> String {
    let mut b = Builder {
        r,
        o,
        vertices: Vec::new(),
        regions: Vec::new(),
        order: Vec::new(),
        transitions: Vec::new(),
        composites: Vec::new(),
        points: Vec::new(),
        n: 0,
        counters: HashMap::new(),
    };
    b.build();
    b.file(name)
}

/// The machines of a seed, by name: `Fuzz<seed>` (sometimes with its own entry and exit points), the submachine it
/// uses, if any, `Sub<seed>`, and the one that submachine uses, if any, `Inner<seed>`. A submachine may be of the
/// other kind than its user.
pub fn machines(seed: u32) -> Vec<(String, String)> {
    let r = &mut Random::new(seed);
    let protocol = r.chance(0.2);
    let points = r.chance(0.2);
    let main = format!("Fuzz{seed}");
    if !r.chance(0.4) {
        let text = machine(r, &main, Options { protocol, depth: 2, points, submachine: None });
        return vec![(main, text)];
    }
    let kind = |r: &mut Random, user: bool| if r.chance(0.25) { !user } else { user };
    let sub_protocol = kind(r, protocol);
    let mut out = Vec::new();
    let mut inner = None;
    if r.chance(0.35) {
        let name = format!("Inner{seed}");
        let protocol = kind(r, sub_protocol);
        out.push((name.clone(), machine(r, &name, Options { protocol, depth: 1, points: true, submachine: None })));
        inner = Some(name);
    }
    let sub = format!("Sub{seed}");
    let text = machine(r, &sub, Options { protocol: sub_protocol, depth: 1, points: true, submachine: inner });
    out.push((sub.clone(), text));
    let text = machine(r, &main, Options { protocol, depth: 2, points, submachine: Some(sub) });
    out.insert(0, (main, text));
    out
}
