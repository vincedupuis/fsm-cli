//! The layout file: `<Name>.fsm.layout`, beside a machine's `<Name>.fsm`, holds its drawing (README.md, "The
//! .fsm.layout file format", and `schemas/fsm-layout.schema.json`). It mirrors the model file, with the same nesting
//! and names; places are relative to their owner.
//!
//! `read_layout` gives every vertex of a model its place (absolute, rounded to 0.1) and every transition its route,
//! from the layout file's text: the problems of a text or shape it can't use (it is then left out entirely), and
//! warnings for the entries that match nothing in the model, which are left out. Elements without an entry are placed
//! automatically: default size, the first free spot beside the elements already in their region, their state growing
//! to fit; the machine's top state, around what it holds.

use std::collections::{HashMap, HashSet};

use crate::format::{Problem, split_events};
use crate::geometry::{self, Diagram, Rect};
use crate::json::{self, Field, Node};
use crate::model::{FsmModel, PointKind, Region, TOP, TransitionKind, Vertex, VertexType, unresolved};

/// The size of each kind of vertex when the layout has none, and always for the kinds that can't be resized.
pub fn default_size(t: VertexType) -> (f64, f64) {
    match t {
        VertexType::State => (140.0, 60.0),
        VertexType::Final | VertexType::ShallowHistory | VertexType::DeepHistory => (26.0, 26.0),
        VertexType::Initial | VertexType::Terminate => (20.0, 20.0),
        VertexType::Choice => (28.0, 28.0),
        VertexType::Junction => (14.0, 14.0),
        VertexType::Fork | VertexType::Join => (90.0, 8.0),
        VertexType::EntryPoint | VertexType::ExitPoint | VertexType::ConnectionPointRef => (16.0, 16.0),
        VertexType::Comment => (160.0, 64.0),
    }
}

/// The kinds whose width and height the layout holds.
pub fn resizable(t: VertexType) -> bool {
    matches!(t, VertexType::State | VertexType::Comment | VertexType::Fork | VertexType::Join)
}

/// The keys of `itemColors`, in the order they are written: `background` is the fill of a composite state's regions,
/// the others are the model file's fields.
pub const ITEM_COLOR_KEYS: [&str; 11] = [
    "background",
    "entry",
    "exit",
    "do",
    "defer",
    "invariant",
    "trigger",
    "guard",
    "action",
    "precondition",
    "postcondition",
];

/// A color of the layout file: `#rrggbb`, lowercase.
pub fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `Math.round`: halves toward +∞.
pub fn js_round(n: f64) -> f64 {
    if !n.is_finite() {
        return n;
    }
    let r = (n + 0.5).floor();
    // (n + 0.5) can round up in floating point for the largest number below 0.5.
    if r - n > 0.5 { r - 1.0 } else { r }
}

/// A number rounded to 0.1, as layout files hold them.
pub fn n1(n: f64) -> f64 {
    js_round(n * 10.0) / 10.0
}

/// `Math.max` of two numbers: NaN when either is.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// `Math.min` of two numbers: NaN when either is.
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionLayout {
    Horizontal,
    Vertical,
}

/// A point of the drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xy {
    pub x: f64,
    pub y: f64,
}

/// Where a vertex is drawn, and how.
#[derive(Debug, Clone, PartialEq)]
pub struct VertexLayout {
    /// Left and top, absolute.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Its color (an initial or history pseudostate has its transition's).
    pub color: Option<String>,
    /// Its items' colors, by the keys of ITEM_COLOR_KEYS, in the file's order.
    pub item_colors: Vec<(String, String)>,
    pub group: Option<String>,
    /// A state's: how its regions are arranged (None: the default, vertical).
    pub region_layout: Option<RegionLayout>,
}

/// How a transition is drawn.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TransitionLayout {
    /// Its bend points, absolute (None: a straight line, or the default loop).
    pub bends: Option<Vec<Xy>>,
    /// Where its label is, from the middle of the line.
    pub label: Option<Xy>,
    pub color: Option<String>,
    pub item_colors: Vec<(String, String)>,
}

/// What reading a layout file gives.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// By index in the model's `vertices`.
    pub vertices: Vec<VertexLayout>,
    /// By index in the model's `transitions`.
    pub transitions: Vec<TransitionLayout>,
    /// The sizes of a state's regions that have one, by region id: their extent along the state's region layout.
    pub region_sizes: HashMap<String, f64>,
    /// How many vertices had no place in the file and were placed automatically.
    pub placed: usize,
    /// Why the file can't be used: its JSON syntax error, or every problem of its shape. It is then left out
    /// entirely.
    pub problems: Vec<Problem>,
    /// Entries of a file that could be used that match nothing in the model: they are left out.
    pub warnings: Vec<Problem>,
}

// ------------------------------------------------------------------ shape

const REGION_FIELDS: [&str; 4] = ["initial", "history", "deepHistory", "elements"];

/// The fields of an element (some are a state's only), and of the layout for the machine's top state, besides the
/// region fields.
const STATE_FIELDS: [&str; 10] =
    ["x", "y", "width", "height", "color", "itemColors", "regionLayout", "transitions", "points", "regions"];

fn is_num(n: &Node) -> bool {
    n.number().is_some()
}

struct Shape {
    problems: Vec<Problem>,
}

impl Shape {
    fn add(&mut self, line: usize, message: String) {
        self.problems.push(Problem { line, message });
    }

    fn check(
        &mut self,
        node: &Node,
        what: &str,
        allowed: &[&str],
        required: &[&str],
        each: &mut dyn FnMut(&mut Self, &Field),
    ) {
        let Some(fields) = node.fields() else {
            self.add(node.line, format!("{what} must be an object."));
            return;
        };
        for f in fields {
            if allowed.contains(&f.key.as_str()) {
                each(self, f);
            } else {
                self.add(f.line, format!("Unknown field '{}' in {what}.", f.key));
            }
        }
        for r in required {
            if !fields.iter().any(|f| r.split('|').any(|k| f.key == k)) {
                let r = r.split('|').next().unwrap_or(r);
                self.add(node.line, format!("Missing field '{r}' in {what}."));
            }
        }
        if fields.iter().any(|f| f.key == "regions") {
            for f in fields {
                if REGION_FIELDS.contains(&f.key.as_str()) {
                    self.add(f.line, format!("Field '{}' cannot be used with 'regions'.", f.key));
                }
            }
        }
    }

    fn point(&mut self, n: &Node, what: &str) {
        self.check(n, what, &["x", "y"], &["x", "y"], &mut |s, f| {
            if !is_num(&f.value) {
                s.add(f.value.line, format!("Field '{}' must be a number.", f.key));
            }
        });
    }

    fn list_of(&mut self, f: &Field, item: &mut dyn FnMut(&mut Self, &Node)) {
        match f.value.items() {
            None => self.add(f.value.line, format!("Field '{}' must be a list.", f.key)),
            Some(items) => {
                for n in items {
                    item(self, n);
                }
            }
        }
    }

    fn common(&mut self, f: &Field) {
        match f.key.as_str() {
            "x" | "y" | "width" | "height" | "size" => {
                if !is_num(&f.value) {
                    self.add(f.value.line, format!("Field '{}' must be a number.", f.key));
                }
            }
            "name" | "trigger" | "target" | "group" => {
                if f.value.str().is_none() {
                    self.add(f.value.line, format!("Field '{}' must be a text.", f.key));
                }
            }
            "color" => {
                if !f.value.str().is_some_and(is_color) {
                    self.add(f.value.line, "Field 'color' must be a color (#rrggbb).".into());
                }
            }
            "itemColors" => {
                self.check(&f.value, "'itemColors'", &ITEM_COLOR_KEYS, &[], &mut |s, g| {
                    if !g.value.str().is_some_and(is_color) {
                        s.add(g.value.line, format!("Field '{}' must be a color (#rrggbb).", g.key));
                    }
                });
            }
            "label" => self.point(&f.value, "'label'"),
            "bends" => self.list_of(f, &mut |s, n| s.point(n, "a bend point")),
            "regionLayout" => {
                if !matches!(f.value.str(), Some("horizontal" | "vertical")) {
                    self.add(f.value.line, "Field 'regionLayout' must be \"horizontal\" or \"vertical\".".into());
                }
            }
            "transitions" => self.list_of(f, &mut |s, n| {
                s.check(
                    n,
                    "a transition",
                    &["trigger", "target", "bends", "label", "color", "itemColors"],
                    &[],
                    &mut |s, g| s.common(g),
                )
            }),
            "points" => self.list_of(f, &mut |s, n| {
                s.check(
                    n,
                    "a point",
                    &["name", "x", "y", "color", "itemColors", "group", "transitions"],
                    &["name"],
                    &mut |s, g| s.common(g),
                )
            }),
            "initial" | "history" | "deepHistory" => {
                let what = format!("'{}'", f.key);
                self.check(
                    &f.value,
                    &what,
                    &["x", "y", "group", "bends", "label", "color", "itemColors"],
                    &[],
                    &mut |s, g| s.common(g),
                );
            }
            "elements" => self.list_of(f, &mut |s, n| {
                let allowed: Vec<&str> = [&["name", "group"], &STATE_FIELDS[..], &REGION_FIELDS[..]].concat();
                s.check(n, "an element", &allowed, &["name"], &mut |s, g| s.common(g))
            }),
            "regions" => self.list_of(f, &mut |s, n| {
                s.check(
                    n,
                    "a region",
                    &["name", "size", "initial", "history", "deepHistory", "elements"],
                    &["name"],
                    &mut |s, g| s.common(g),
                )
            }),
            _ => {}
        }
    }
}

/// The problems of a layout file's shape, in the file's order.
pub fn shape_problems(root: &Node) -> Vec<Problem> {
    if root.fields().is_none() {
        return vec![Problem { line: root.line, message: "The layout file must hold a JSON object.".into() }];
    }
    let mut s = Shape { problems: Vec::new() };
    let allowed: Vec<&str> = [&["$schema", "version", "format"], &STATE_FIELDS[..], &REGION_FIELDS[..]].concat();
    s.check(root, "the layout", &allowed, &["version|format"], &mut |s, f| {
        // `format`: the field's name before `version`, read the same way, never written.
        if f.key == "version" || f.key == "format" {
            if f.value.number() != Some(1.0) {
                s.add(f.value.line, format!("Field '{}' must be 1.", f.key));
            }
        } else if f.key == "$schema" {
            if f.value.str().is_none() {
                s.add(f.value.line, "Field '$schema' must be a text.".into());
            }
        } else {
            s.common(f);
        }
    });
    s.problems
}

// ------------------------------------------------------------------ the model's tree

fn list<'a>(node: &'a Node, key: &str) -> &'a [Node] {
    node.get(key).and_then(|f| f.value.items()).unwrap_or(&[])
}

fn get_str<'a>(node: &'a Node, key: &str) -> Option<&'a str> {
    node.get(key).and_then(|f| f.value.str())
}

fn get_num(node: &Node, key: &str) -> Option<f64> {
    node.get(key).and_then(|f| f.value.number())
}

/// Owners and references in the model.
struct Index<'m> {
    m: &'m FsmModel,
    /// Vertex id → index (the first vertex with that id).
    v: HashMap<&'m str, usize>,
    /// Region id → owning state.
    region_owner: HashMap<&'m str, usize>,
    regions: HashMap<&'m str, &'m Region>,
}

impl<'m> Index<'m> {
    fn new(m: &'m FsmModel) -> Index<'m> {
        let mut ix = Index { m, v: HashMap::new(), region_owner: HashMap::new(), regions: HashMap::new() };
        for (i, v) in m.vertices.iter().enumerate() {
            ix.v.entry(&v.id).or_insert(i);
            for r in &v.regions {
                ix.region_owner.insert(&r.id, i);
                ix.regions.insert(&r.id, r);
            }
        }
        ix
    }

    fn vertex(&self, id: &str) -> Option<&'m Vertex> {
        self.v.get(id).map(|&i| &self.m.vertices[i])
    }

    /// A point on a state's border: an entry or exit point of a state, or a connection point reference.
    fn is_border(&self, v: &Vertex) -> bool {
        v.vtype == VertexType::ConnectionPointRef
            || (matches!(v.vtype, VertexType::EntryPoint | VertexType::ExitPoint) && self.v.contains_key(&*v.parent))
    }

    /// The owner of a region in references to its pseudostates: the region when it is named (an item of `regions`:
    /// always, when there are several), else its state.
    fn region_ref_owner(&self, region_id: &str) -> String {
        let (Some(r), Some(&o)) = (self.regions.get(region_id), self.region_owner.get(region_id)) else {
            return String::new();
        };
        let state = &self.m.vertices[o];
        if state.regions.len() > 1 || !r.name.is_empty() { r.name.clone() } else { state.name.clone() }
    }

    /// The name of a point in the layout file: a connection point reference's is the submachine's point's.
    fn point_name(v: &Vertex) -> &str {
        if v.vtype == VertexType::ConnectionPointRef { &v.point_ref } else { &v.name }
    }

    /// The reference to a vertex, as the model file writes it.
    fn reference(&self, id: &str) -> String {
        if let Some(u) = unresolved(id) {
            return u.to_string();
        }
        let Some(v) = self.vertex(id) else { return id.to_string() };
        match v.vtype {
            VertexType::Initial | VertexType::ShallowHistory | VertexType::DeepHistory => format!(
                "{}.{}",
                self.region_ref_owner(&v.parent),
                match v.vtype {
                    VertexType::Initial => "initial",
                    VertexType::ShallowHistory => "history",
                    _ => "deepHistory",
                }
            ),
            _ if self.is_border(v) => {
                format!("{}.{}", self.vertex(&v.parent).map(|p| p.name.as_str()).unwrap_or(""), Index::point_name(v))
            }
            _ => v.name.clone(),
        }
    }

    /// The state a vertex's place is relative to (None: the machine's top state's is absolute).
    fn owner(&self, v: &Vertex) -> Option<usize> {
        if self.is_border(v) { self.v.get(&*v.parent).copied() } else { self.region_owner.get(&*v.parent).copied() }
    }

    /// The states containing a vertex, innermost first (the vertex itself when it is a state).
    fn chain(&self, id: &str) -> Vec<usize> {
        let mut out = Vec::new();
        let mut cur = self.v.get(id).copied();
        if let Some(i) = cur
            && self.m.vertices[i].vtype != VertexType::State
        {
            cur = self.owner(&self.m.vertices[i]);
        }
        let mut seen = HashSet::new();
        while let Some(i) = cur {
            if !seen.insert(i) {
                break;
            }
            out.push(i);
            cur = self.owner(&self.m.vertices[i]);
        }
        out
    }

    /// The innermost state that contains both ends of a transition (or is one of them), or None: its bend points are
    /// relative to it.
    fn frame(&self, ti: usize) -> Option<usize> {
        let t = &self.m.transitions[ti];
        let g: HashSet<usize> = self.chain(&t.target).into_iter().collect();
        self.chain(&t.source).into_iter().find(|v| g.contains(v))
    }
}

// ------------------------------------------------------------------ reading

const ELEMENT_TYPES: [VertexType; 8] = [
    VertexType::State,
    VertexType::Choice,
    VertexType::Junction,
    VertexType::Fork,
    VertexType::Join,
    VertexType::Final,
    VertexType::Terminate,
    VertexType::Comment,
];

const PSEUDO_FIELDS: [(&str, VertexType, &str); 3] = [
    ("initial", VertexType::Initial, "initial pseudostate"),
    ("history", VertexType::ShallowHistory, "shallow history"),
    ("deepHistory", VertexType::DeepHistory, "deep history"),
];

fn is_element(t: VertexType) -> bool {
    ELEMENT_TYPES.contains(&t)
}

fn item_colors_of(entry: &Node) -> Vec<(String, String)> {
    let Some(fields) = entry.get("itemColors").and_then(|f| f.value.fields()) else { return Vec::new() };
    fields
        .iter()
        .filter(|f| ITEM_COLOR_KEYS.contains(&f.key.as_str()))
        .filter_map(|f| f.value.str().filter(|c| is_color(c)).map(|c| (f.key.clone(), c.to_string())))
        .collect()
}

struct Reader<'a, 'm> {
    ix: Index<'m>,
    out: Layout,
    /// Places relative to the owner, by vertex.
    rel: HashMap<usize, (f64, f64)>,
    /// The vertices with a place (from the file, or given one).
    placed: HashSet<usize>,
    /// Each transition's entry (the last one matched).
    routes: Vec<(usize, &'a Node)>,
}

impl<'a> Reader<'a, '_> {
    fn warn(&mut self, line: usize, message: String) {
        self.out.warnings.push(Problem { line, message });
    }

    fn route(&mut self, ti: usize, e: &'a Node) {
        match self.routes.iter_mut().find(|(t, _)| *t == ti) {
            Some(r) => r.1 = e,
            None => self.routes.push((ti, e)),
        }
    }

    /// The place, size, colors and group of an entry; `with_colors` false for an initial or history pseudostate,
    /// whose colors are its transition's.
    fn set_box(&mut self, vi: usize, entry: &Node, with_colors: bool) {
        if let (Some(x), Some(y)) = (get_num(entry, "x"), get_num(entry, "y")) {
            self.rel.insert(vi, (x, y));
            self.placed.insert(vi);
        }
        let vtype = self.ix.m.vertices[vi].vtype;
        let (dw, dh) = default_size(vtype);
        let v = &mut self.out.vertices[vi];
        v.w = match get_num(entry, "width") {
            Some(w) if resizable(vtype) && w > 0.0 => w,
            _ => dw,
        };
        v.h = match get_num(entry, "height") {
            Some(h) if resizable(vtype) && h > 0.0 => h,
            _ => dh,
        };
        if with_colors {
            if let Some(c) = get_str(entry, "color").filter(|c| is_color(c)) {
                v.color = Some(c.to_string());
            }
            let ic = item_colors_of(entry);
            if !ic.is_empty() {
                v.item_colors = ic;
            }
        }
        if let Some(g) = get_str(entry, "group").filter(|g| !g.is_empty()) {
            v.group = Some(g.to_string());
        }
    }

    /// Matches transition entries to the transitions leaving `source`: by trigger and target, then by order.
    fn match_transitions(&mut self, source: usize, entries: &'a [Node]) {
        let source_id = &self.ix.m.vertices[source].id;
        let list: Vec<usize> =
            (0..self.ix.m.transitions.len()).filter(|&i| self.ix.m.transitions[i].source == *source_id).collect();
        let mut used = HashSet::new();
        for e in entries {
            // The trigger as the model file may write it (`a,b`): the events it names.
            let trigger = split_events(get_str(e, "trigger").unwrap_or("")).join(", ");
            let target = get_str(e, "target");
            let found = list.iter().copied().find(|&i| {
                let x = &self.ix.m.transitions[i];
                !used.contains(&i)
                    && x.triggers.join(", ") == trigger
                    && if x.kind == TransitionKind::Internal {
                        target.is_none()
                    } else {
                        Some(self.ix.reference(&x.target).as_str()) == target
                    }
            });
            let Some(ti) = found else {
                let from = self.ix.reference(&self.ix.m.vertices[source].id);
                let what = match (trigger.is_empty(), target) {
                    (false, Some(t)) => format!("transition '{trigger}' to '{t}'"),
                    (true, Some(t)) => format!("transition to '{t}' without a trigger"),
                    (false, None) => format!("internal transition '{trigger}'"),
                    (true, None) => "internal transition without a trigger".to_string(),
                };
                self.warn(e.line, format!("'{from}' has no {what} left in the model."));
                continue;
            };
            used.insert(ti);
            self.route(ti, e);
        }
    }

    /// The entry of a state (the layout itself for the machine's top state): its place, how its regions are arranged,
    /// its transitions, its points, then what its regions hold.
    fn apply_state(&mut self, vi: usize, e: &'a Node) {
        self.set_box(vi, e, true);
        match get_str(e, "regionLayout") {
            Some("horizontal") => self.out.vertices[vi].region_layout = Some(RegionLayout::Horizontal),
            Some("vertical") => self.out.vertices[vi].region_layout = Some(RegionLayout::Vertical),
            _ => {}
        }
        self.apply_content(vi, e);
    }

    /// What the entry of an element, or the layout, holds: its transitions, points and regions.
    fn apply_content(&mut self, vi: usize, e: &'a Node) {
        self.match_transitions(vi, list(e, "transitions"));
        self.apply_points(vi, e);
        let v = &self.ix.m.vertices[vi];
        let regions: Vec<(String, String)> = v.regions.iter().map(|r| (r.id.clone(), r.name.clone())).collect();
        let name = v.name.clone();
        self.apply_regions(&name, &regions, e);
    }

    /// The entries of `points` of a state.
    fn apply_points(&mut self, owner: usize, node: &'a Node) {
        let entries = list(node, "points");
        if entries.is_empty() {
            return;
        }
        let points: Vec<usize> = (0..self.ix.m.vertices.len())
            .filter(|&i| {
                let p = &self.ix.m.vertices[i];
                p.parent == self.ix.m.vertices[owner].id && self.ix.is_border(p)
            })
            .collect();
        let owner_name = self.ix.m.vertices[owner].name.clone();
        let mut used = HashSet::new();
        for e in entries {
            let name = get_str(e, "name");
            let named = |i: &usize| Some(Index::point_name(&self.ix.m.vertices[*i])) == name;
            let Some(pi) = points.iter().copied().find(|i| !used.contains(i) && named(i)) else {
                let name = name.unwrap_or("");
                let message = if points.iter().any(named) {
                    format!("Point '{name}' is given twice.")
                } else {
                    format!("'{owner_name}' has no point '{name}' in the model.")
                };
                self.warn(e.line, message);
                continue;
            };
            used.insert(pi);
            self.set_box(pi, e, true);
            self.match_transitions(pi, list(e, "transitions"));
        }
    }

    /// The region fields of `node` (initial, history, deepHistory, elements) for a region of the model.
    fn apply_region(&mut self, region_id: &str, node: &'a Node) {
        let kids: Vec<usize> = (0..self.ix.m.vertices.len())
            .filter(|&i| {
                let v = &self.ix.m.vertices[i];
                v.parent == region_id && !self.ix.is_border(v)
            })
            .collect();
        let owner = self.ix.region_ref_owner(region_id);
        for (key, vtype, what) in PSEUDO_FIELDS {
            let Some(f) = node.get(key) else { continue };
            let e = &f.value;
            let Some(vi) = kids.iter().copied().find(|&i| self.ix.m.vertices[i].vtype == vtype) else {
                self.warn(f.line, format!("'{owner}' has no {what} in the model."));
                continue;
            };
            self.set_box(vi, e, false);
            let id = &self.ix.m.vertices[vi].id;
            if let Some(ti) = self.ix.m.transitions.iter().position(|x| x.source == *id) {
                self.route(ti, e);
            }
        }
        let mut used = HashSet::new();
        for e in list(node, "elements") {
            let name = get_str(e, "name");
            let named = |i: &usize| {
                let x = &self.ix.m.vertices[*i];
                is_element(x.vtype) && Some(x.name.as_str()) == name
            };
            let Some(vi) = kids.iter().copied().find(|i| !used.contains(i) && named(i)) else {
                let name = name.unwrap_or("");
                let message = if kids.iter().any(named) {
                    format!("Element '{name}' is given twice.")
                } else {
                    format!("'{owner}' has no element '{name}' in the model.")
                };
                self.warn(e.line, message);
                continue;
            };
            used.insert(vi);
            if self.ix.m.vertices[vi].vtype == VertexType::State {
                self.apply_state(vi, e);
            } else {
                self.set_box(vi, e, true);
                self.apply_content(vi, e);
            }
        }
    }

    /// The content of a state (`owner`, its name) with these regions (id, name): the region fields of `node` for a
    /// single unnamed region, else its `regions`.
    fn apply_regions(&mut self, owner: &str, regions: &[(String, String)], node: &'a Node) {
        match node.get("regions").and_then(|f| f.value.items()) {
            None if regions.len() == 1 => self.apply_region(&regions[0].0, node),
            None => {
                for key in REGION_FIELDS {
                    let Some(f) = node.get(key) else { continue };
                    let message = if regions.is_empty() {
                        format!("'{owner}' has no regions in the model: '{key}' matches nothing.")
                    } else {
                        format!("'{owner}' has {} regions in the model: give '{key}' in 'regions'.", regions.len())
                    };
                    self.warn(f.line, message);
                }
            }
            Some(items) => {
                let mut used = HashSet::new();
                for item in items {
                    let name = get_str(item, "name");
                    let named = |r: &(String, String)| Some(r.1.as_str()) == name;
                    let Some(ri) = regions.iter().position(|r| !used.contains(&r.0) && named(r)) else {
                        let name = name.unwrap_or("");
                        let message = if regions.iter().any(named) {
                            format!("Region '{name}' is given twice.")
                        } else {
                            format!("'{owner}' has no region '{name}' in the model.")
                        };
                        self.warn(item.line, message);
                        continue;
                    };
                    let rid = regions[ri].0.clone();
                    used.insert(rid.clone());
                    if let Some(size) = get_num(item, "size").filter(|&s| s > 0.0) {
                        self.out.region_sizes.insert(rid.clone(), size);
                    }
                    self.apply_region(&rid, item);
                }
            }
        }
    }

    /// A vertex's absolute place: its owner's plus its own.
    fn abs(&mut self, vi: usize, done: &mut [bool], visiting: &mut HashSet<usize>) -> (f64, f64) {
        if done[vi] {
            return (self.out.vertices[vi].x, self.out.vertices[vi].y);
        }
        if !visiting.insert(vi) {
            return (0.0, 0.0);
        }
        let o = match self.ix.owner(&self.ix.m.vertices[vi]) {
            Some(oi) => self.abs(oi, done, visiting),
            None => (0.0, 0.0),
        };
        let p = self.rel.get(&vi).copied().unwrap_or((0.0, 0.0));
        let v = &mut self.out.vertices[vi];
        v.x = n1(o.0 + p.0);
        v.y = n1(o.1 + p.1);
        done[vi] = true;
        (v.x, v.y)
    }
}

/// Reads the layout file of `model` (`text`, None when there is none): every vertex's place and every transition's
/// route. A file that isn't valid JSON or has the wrong shape is left out (`problems`), and entries that match
/// nothing are (`warnings`): their elements are placed automatically.
pub fn read_layout(model: &FsmModel, text: Option<&str>) -> Layout {
    let unplaced = VertexLayout {
        x: f64::NAN,
        y: f64::NAN,
        w: 0.0,
        h: 0.0,
        color: None,
        item_colors: Vec::new(),
        group: None,
        region_layout: None,
    };
    let out = Layout {
        vertices: vec![unplaced; model.vertices.len()],
        transitions: vec![TransitionLayout::default(); model.transitions.len()],
        ..Layout::default()
    };
    let mut r = Reader { ix: Index::new(model), out, rel: HashMap::new(), placed: HashSet::new(), routes: Vec::new() };
    let root = match text.map(json::parse) {
        None => None,
        Some(Err(e)) => {
            r.out.problems.push(Problem { line: e.line, message: e.message });
            None
        }
        Some(Ok(root)) => {
            r.out.problems = shape_problems(&root);
            r.out.problems.is_empty().then_some(root)
        }
    };
    if let Some(root) = &root {
        r.apply_state(TOP, root);
    }
    let routes = std::mem::take(&mut r.routes);
    // Without the place of the top state, the places in the file are from the drawing's origin, and it is around them.
    let placed = r.placed.contains(&TOP);
    place(&mut r);

    // Routes, relative to the innermost state containing both ends.
    for (ti, e) in routes {
        let frame = r.ix.frame(ti).filter(|&fi| placed || fi != TOP);
        let o = frame.map_or((0.0, 0.0), |fi| (r.out.vertices[fi].x, r.out.vertices[fi].y));
        let internal = model.transitions[ti].kind == TransitionKind::Internal;
        let t = &mut r.out.transitions[ti];
        if let Some(bends) = e.get("bends").and_then(|f| f.value.items()).filter(|b| !b.is_empty())
            && !internal
        {
            t.bends = Some(
                bends
                    .iter()
                    .map(|b| Xy {
                        x: n1(o.0 + get_num(b, "x").unwrap_or(f64::NAN)),
                        y: n1(o.1 + get_num(b, "y").unwrap_or(f64::NAN)),
                    })
                    .collect(),
            );
        }
        if let Some(label) = e.get("label").map(|f| &f.value)
            && !internal
        {
            t.label =
                Some(Xy { x: get_num(label, "x").unwrap_or(f64::NAN), y: get_num(label, "y").unwrap_or(f64::NAN) });
        }
        if let Some(c) = get_str(e, "color").filter(|c| is_color(c)) {
            t.color = Some(c.to_string());
        }
        let ic = item_colors_of(e);
        if !ic.is_empty() {
            t.item_colors = ic;
        }
    }
    if !placed {
        place_top_state(model, &mut r.out, |i| r.placed.contains(&i));
    }
    r.out
}

/// Sizes and places for the vertices the file doesn't place, then every vertex's absolute place.
fn place(r: &mut Reader) {
    let m = r.ix.m;
    let n = m.vertices.len();
    for (i, v) in r.out.vertices.iter_mut().enumerate() {
        if v.w == 0.0 || v.w.is_nan() || v.h == 0.0 || v.h.is_nan() {
            (v.w, v.h) = default_size(m.vertices[i].vtype);
        }
    }
    // Automatic places, region by region, innermost first: a state grows to hold what was placed in it automatically
    // (a state that grew is in turn new to its own region) before the elements beside it are placed.
    let mut auto: HashSet<usize> = HashSet::new();
    let mut region_ids: Vec<&str> = Vec::new();
    for v in &m.vertices {
        for x in &v.regions {
            region_ids.push(&x.id);
        }
    }
    region_ids.reverse();
    for rid in region_ids {
        let o = r.ix.region_owner[rid];
        let kids: Vec<usize> =
            (0..n).filter(|&i| m.vertices[i].parent == rid && !r.ix.is_border(&m.vertices[i])).collect();
        let index = m.vertices[o].regions.iter().position(|x| x.id == rid).unwrap_or(0);
        for &vi in &kids {
            if r.placed.contains(&vi) {
                continue;
            }
            let placed: Vec<(f64, f64, f64, f64)> = kids
                .iter()
                .filter(|k| r.placed.contains(k))
                .map(|&k| {
                    let p = r.rel[&k];
                    (p.0, p.1, r.out.vertices[k].w, r.out.vertices[k].h)
                })
                .collect();
            let p = if !placed.is_empty() {
                (
                    placed.iter().fold(f64::NEG_INFINITY, |a, b| js_max(a, b.0 + b.2)) + 40.0,
                    placed.iter().fold(f64::INFINITY, |a, b| js_min(a, b.1)),
                )
            } else {
                (30.0, 50.0 + index as f64 * 80.0)
            };
            r.rel.insert(vi, (n1(p.0), n1(p.1)));
            r.placed.insert(vi);
            auto.insert(vi);
            r.out.placed += 1;
        }
        if index == 0 && (o != TOP || r.placed.contains(&TOP)) {
            // The state grows to hold its content.
            let ids: HashSet<&str> = m.vertices[o].regions.iter().map(|x| x.id.as_str()).collect();
            let kids: Vec<usize> = (0..n)
                .filter(|&k| ids.contains(m.vertices[k].parent.as_str()) && !r.ix.is_border(&m.vertices[k]))
                .collect();
            if kids.iter().any(|k| auto.contains(k)) {
                let before = (r.out.vertices[o].w, r.out.vertices[o].h);
                for k in kids {
                    let p = r.rel.get(&k).copied().unwrap_or((f64::NAN, f64::NAN));
                    let (kw, kh) = (r.out.vertices[k].w, r.out.vertices[k].h);
                    let v = &mut r.out.vertices[o];
                    v.w = js_max(v.w, n1(p.0 + kw + 20.0));
                    v.h = js_max(v.h, n1(p.1 + kh + 20.0));
                }
                let v = &r.out.vertices[o];
                if v.w != before.0 || v.h != before.1 {
                    auto.insert(o);
                }
            }
        }
    }
    // Points without a place: on their state's border, those of a top state without a place once it has one
    // (`place_top_state`).
    let top_placed = r.placed.contains(&TOP);
    for vi in 0..n {
        let v = &m.vertices[vi];
        if !r.ix.is_border(v) || r.placed.contains(&vi) {
            continue;
        }
        let Some(&oi) = r.ix.v.get(v.parent.as_str()) else { continue };
        r.out.placed += 1;
        if oi == TOP && !top_placed {
            continue;
        }
        let order = (0..vi).filter(|&p| r.ix.is_border(&m.vertices[p]) && !r.placed.contains(&p));
        let at = point_place(m, &r.out, oi, vi, order);
        r.rel.insert(vi, at);
    }
    // Absolute places, owners first.
    let mut done = vec![false; n];
    for vi in 0..n {
        let mut visiting = HashSet::new();
        r.abs(vi, &mut done, &mut visiting);
    }
}

/// Where point `vi`, which has no place, goes on the border of state `oi`, relative to it: an entry on the left, an
/// exit on the right, 24 apart from the top. `before`: the points without a place before it.
fn point_place(m: &FsmModel, out: &Layout, oi: usize, vi: usize, before: impl Iterator<Item = usize>) -> (f64, f64) {
    let v = &m.vertices[vi];
    let exit = v.vtype == VertexType::ExitPoint
        || (v.vtype == VertexType::ConnectionPointRef && v.point_kind == PointKind::Exit);
    let same = |p: &usize| m.vertices[*p].parent == v.parent && m.vertices[*p].vtype == v.vtype;
    let i = before.filter(same).count() as f64;
    let (o, p) = (&out.vertices[oi], &out.vertices[vi]);
    let x = if exit { o.w - p.w / 2.0 } else { -p.w / 2.0 };
    (n1(x), n1(js_min(o.h - p.h, 10.0 + i * 24.0)))
}

/// How far the border of the machine's top state is from what it holds, when it is placed automatically.
const TOP_MARGIN: f64 = 20.0;

/// Places the machine's top state around what is drawn inside it, whose places `layout` has, absolute, and around the
/// drawing's origin; then its points on its border: those with a place (`placed`), where it is nearest, the others as any state's.
pub fn place_top_state(m: &FsmModel, layout: &mut Layout, placed: impl Fn(usize) -> bool) {
    let in_top = |i: usize| m.top().regions.iter().any(|r| r.id == m.vertices[i].parent);
    let kids: Vec<usize> = (0..m.vertices.len()).filter(|&i| in_top(i)).collect();
    let points: Vec<usize> = (0..m.vertices.len())
        .filter(|&i| m.vertices[i].parent == m.top().id && m.vertices[i].vtype != VertexType::State)
        .collect();
    let rect = |layout: &Layout, i: usize| {
        let v = &layout.vertices[i];
        Rect { x: v.x, y: v.y, w: v.w, h: v.h }
    };
    let (w, h) = default_size(VertexType::State);
    let (mut x1, mut y1, mut x2, mut y2) = (0.0f64, 0.0f64, w, h);
    let centers = points.iter().filter(|&&i| placed(i)).map(|&i| rect(layout, i).center());
    for c in centers.filter(|c| c.x.is_finite() && c.y.is_finite()) {
        (x1, y1, x2, y2) = (x1.min(c.x), y1.min(c.y), x2.max(c.x), y2.max(c.y));
    }
    let inside = Diagram::new(m, layout).inside_bounds();
    if let Some(b) = inside {
        x1 = x1.min(b.x - TOP_MARGIN);
        x2 = x2.max(b.x + b.w + TOP_MARGIN);
        y2 = y2.max(b.y + b.h + TOP_MARGIN);
    }
    (x1, x2) = (x1.floor(), x2.ceil());
    layout.vertices[TOP].w = x2 - x1;
    // Its compartments depend on its width.
    let header = Diagram::new(m, layout).header_height(TOP);
    if let Some(b) = inside {
        y1 = y1.min(b.y - TOP_MARGIN - header);
    }
    (y1, y2) = (y1.floor(), y2.ceil());
    let top = Rect { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
    let v = &mut layout.vertices[TOP];
    (v.x, v.y, v.w, v.h) = (top.x, top.y, top.w, top.h);
    arrange_top(m, layout, &kids, Rect { y: top.y + header, h: top.h - header, ..top });
    for &i in &points {
        let b = rect(layout, i);
        let (x, y) = if placed(i) {
            let p = geometry::border_point(top, b.center());
            (p.x - b.w / 2.0, p.y - b.h / 2.0)
        } else {
            let before = points.iter().copied().filter(|&p| p < i && !placed(p));
            let (x, y) = point_place(m, layout, TOP, i, before);
            (top.x + x, top.y + y)
        };
        (layout.vertices[i].x, layout.vertices[i].y) = (n1(x), n1(y));
    }
}

/// The regions of a top state placed around them, when it has several and the file doesn't arrange them: one under the
/// other, or side by side, in the order of the model, each holding its own elements (`area`: theirs all together). As
/// equal parts, when their elements are mixed.
fn arrange_top(m: &FsmModel, out: &mut Layout, kids: &[usize], area: Rect) {
    let regions = &m.top().regions;
    if regions.len() < 2 || regions.iter().any(|x| out.region_sizes.contains_key(&x.id)) {
        return;
    }
    for layout in [RegionLayout::Vertical, RegionLayout::Horizontal] {
        // Each region's extent: from the start of its first element to the end of its last one.
        let extent = |id: &str| {
            kids.iter().filter(|&&i| m.vertices[i].parent == id).fold(
                (f64::INFINITY, f64::NEG_INFINITY),
                |(a, b), i| {
                    let v = &out.vertices[*i];
                    let (from, size) = if layout == RegionLayout::Horizontal { (v.x, v.w) } else { (v.y, v.h) };
                    (a.min(from), b.max(from + size))
                },
            )
        };
        let extents: Vec<(f64, f64)> = regions.iter().map(|x| extent(&x.id)).collect();
        if extents.iter().any(|e| e.0 > e.1) || extents.windows(2).any(|e| e[0].1 > e[1].0) {
            continue;
        }
        let mut at = if layout == RegionLayout::Horizontal { area.x } else { area.y };
        for (x, e) in regions.iter().zip(extents.windows(2)) {
            let end = n1((e[0].1 + e[1].0) / 2.0);
            out.region_sizes.insert(x.id.clone(), n1(end - at));
            at = end;
        }
        if layout == RegionLayout::Horizontal {
            out.vertices[TOP].region_layout = Some(layout);
        }
        return;
    }
}
