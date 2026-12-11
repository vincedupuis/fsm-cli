//! The geometry of a machine's drawing: what is drawn where, from the model and its layout (`layout::read_layout`):
//! a state's compartments and regions, the shapes' outlines, the route of each transition and the place of its label,
//! a comment's lines, and the bounds of the whole drawing. Text is measured with an estimate (`estimate_width`), so
//! the drawing doesn't depend on fonts.

use std::collections::{HashMap, HashSet};

use crate::format::split_events;
use crate::json;
use crate::layout::{Layout, RegionLayout, VertexLayout, Xy, is_color};
use crate::model::{
    FsmModel, MachineKind, PointKind, TOP, Transition, TransitionKind, UNRESOLVED, Vertex, VertexType, js_trim,
};

pub const NAME_HEIGHT: f64 = 24.0;
pub const LINE_HEIGHT: f64 = 14.0;
pub const LABEL_LINE_HEIGHT: f64 = 13.0;
/// Smallest distance between a state and the far corner of its self-transition loop, and between its ends and that
/// corner of the state.
pub const LOOP_MIN_GAP: f64 = 10.0;
/// How far an external transition into its source's inside goes out of the border, and along it.
pub const HOOK: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn center(&self) -> Xy {
        Xy { x: self.x + self.w / 2.0, y: self.y + self.h / 2.0 }
    }
}

/// The bounds of the points added.
struct Bounds {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Default for Bounds {
    fn default() -> Bounds {
        Bounds { x1: f64::INFINITY, y1: f64::INFINITY, x2: f64::NEG_INFINITY, y2: f64::NEG_INFINITY }
    }
}

impl Bounds {
    fn add(&mut self, x: f64, y: f64) {
        self.x1 = self.x1.min(x);
        self.y1 = self.y1.min(y);
        self.x2 = self.x2.max(x);
        self.y2 = self.y2.max(y);
    }

    fn rect(&self) -> Rect {
        Rect { x: self.x1, y: self.y1, w: self.x2 - self.x1, h: self.y2 - self.y1 }
    }
}

/// The area of a region inside its state.
#[derive(Debug, Clone)]
pub struct RegionRect {
    pub id: String,
    pub name: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// Where a transition's label is: [up], the label sits above the line, so a stacked label grows upward.
#[derive(Debug, Clone, Copy)]
pub struct LabelPlacement {
    pub x: f64,
    pub y: f64,
    pub anchor: Anchor,
    pub up: bool,
}

/// What a comment is attached to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Attached {
    Vertex(usize),
    /// A region of a state, by the state and the region's index.
    Region(usize, usize),
    Transition(usize),
}

/// A machine with its layout: the model's tree, and every vertex's and transition's place.
pub struct Diagram<'a> {
    pub model: &'a FsmModel,
    pub layout: &'a Layout,
    vertices: HashMap<&'a str, usize>,
    /// Region id → its state and its index there.
    region_owner: HashMap<&'a str, (usize, usize)>,
}

/// `Math.round`-like rounding to 0.1, as the drawing writes numbers.
pub fn r1(n: f64) -> f64 {
    (n * 10.0 + 0.5).floor() / 10.0
}

pub fn dist(a: Xy, b: Xy) -> f64 {
    ((b.x - a.x) * (b.x - a.x) + (b.y - a.y) * (b.y - a.y)).sqrt()
}

fn clamp(n: f64, min: f64, max: f64) -> f64 {
    max.min(n).max(min)
}

/// The length JavaScript gives a text (UTF-16 units).
fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Estimated width of a text in the 11px diagram font: 6.6 px a UTF-16 unit, two units for a wide character
/// (`is_wide`; one outside the Basic Multilingual Plane, an emoji, is two units already), none for a mark drawn on
/// the character before it (`is_mark`).
pub fn estimate_width(text: &str) -> f64 {
    text.chars()
        .map(|c| {
            if is_wide(c) {
                2
            } else if is_mark(c) {
                0
            } else {
                c.len_utf16()
            }
        })
        .sum::<usize>() as f64
        * 6.6
}

/// A character of no width of its own: a combining accent, a Hebrew or Arabic vowel point, a Devanagari or Thai vowel
/// or tone mark drawn over or under the letter before it, a zero-width space or joiner, a direction mark, a variation
/// selector.
fn is_mark(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C5 | 0x05C7
        | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8
        | 0x06EA..=0x06ED | 0x0900..=0x0902 | 0x093A | 0x093C | 0x0941..=0x0948 | 0x094D | 0x0951..=0x0957
        | 0x0962..=0x0963 | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x200B..=0x200F | 0xFE00..=0xFE0F)
}

/// A character of the Basic Multilingual Plane about twice as wide as a Latin letter: Chinese, Japanese and Korean
/// characters, their punctuation, full-width forms.
fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6)
}

/// What a submachine state shows after its name: the machine's name, which is its file's.
fn machine_label(href: &str) -> &str {
    let file = href.rsplit('/').next().unwrap_or(href);
    file.strip_suffix(".fsm").unwrap_or(file)
}

/// A name as the drawing shows it: nothing for a generated one (ending with `*`).
pub fn shown(name: &str) -> &str {
    if name.ends_with('*') { "" } else { name }
}

/// The color of an element's item: its own (`itemColors`), else the element's, else None.
pub fn item_color(own: &Option<String>, items: &[(String, String)], key: &str) -> Option<String> {
    items.iter().find(|(k, _)| k == key).map(|(_, c)| c.clone()).filter(|c| is_color(c)).or_else(|| own.clone())
}

/// Splits a text into the lines drawn in a box `width` wide, wrapping at spaces (or inside words too long for a line).
pub fn comment_lines(text: &str, width: f64) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let para = para.strip_suffix('\r').unwrap_or(para);
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || estimate_width(&candidate) <= width {
                line = candidate;
            } else {
                lines.push(line);
                line = word.to_string();
            }
            while js_len(&line) > 1 && estimate_width(&line) > width {
                let chars: Vec<char> = line.chars().collect();
                let mut k = chars.len() - 1;
                while k > 1 && estimate_width(&chars[..k].iter().collect::<String>()) > width {
                    k -= 1;
                }
                lines.push(chars[..k].iter().collect());
                line = chars[k..].iter().collect();
            }
        }
        lines.push(line);
    }
    lines
}

/// `t1, t2 [guard] / action`, or `[pre] t / [post]` in a protocol machine.
pub fn transition_label(model: &FsmModel, t: &Transition) -> String {
    let trig = t.triggers.join(", ");
    let mut s = String::new();
    if model.kind == MachineKind::Protocol {
        if !t.precondition.is_empty() {
            s += &format!("[{}] ", t.precondition);
        }
        s += &trig;
        if !t.postcondition.is_empty() {
            s += &format!(" / [{}]", t.postcondition);
        }
    } else {
        s += &trig;
        if !t.guard.is_empty() {
            s += &format!(" [{}]", t.guard);
        }
        if !t.action.is_empty() {
            s += &format!(" / {}", t.action);
        }
    }
    js_trim(&s).to_string()
}

/// A transition's label as stacked lines, with the item each one shows (its key in `itemColors`): events,
/// `[guard]`, `/ action` (in a protocol machine `[pre]`, events, `/ [post]`).
pub fn transition_label_items(model: &FsmModel, t: &Transition) -> Vec<(&'static str, String)> {
    let trig = t.triggers.join(", ");
    let wrap =
        |s: &str, before: &str, after: &str| if s.is_empty() { String::new() } else { format!("{before}{s}{after}") };
    let lines = if model.kind == MachineKind::Protocol {
        vec![
            ("precondition", wrap(&t.precondition, "[", "]")),
            ("trigger", trig),
            ("postcondition", wrap(&t.postcondition, "/ [", "]")),
        ]
    } else {
        vec![("trigger", trig), ("guard", wrap(&t.guard, "[", "]")), ("action", wrap(&t.action, "/ ", ""))]
    };
    lines.into_iter().filter(|l| !l.1.is_empty()).collect()
}

impl<'a> Diagram<'a> {
    pub fn new(model: &'a FsmModel, layout: &'a Layout) -> Diagram<'a> {
        let mut d = Diagram { model, layout, vertices: HashMap::new(), region_owner: HashMap::new() };
        for (i, v) in model.vertices.iter().enumerate() {
            d.vertices.insert(&v.id, i);
            for (k, r) in v.regions.iter().enumerate() {
                d.region_owner.insert(&r.id, (i, k));
            }
        }
        d
    }

    pub fn vertex(&self, id: &str) -> Option<usize> {
        self.vertices.get(id).copied()
    }

    pub fn place(&self, vi: usize) -> &VertexLayout {
        &self.layout.vertices[vi]
    }

    pub fn rect(&self, vi: usize) -> Rect {
        let p = self.place(vi);
        Rect { x: p.x, y: p.y, w: p.w, h: p.h }
    }

    /// A point on a state's border: an entry or exit point of a state, or a connection point reference.
    pub fn is_border(&self, v: &Vertex) -> bool {
        v.vtype == VertexType::ConnectionPointRef
            || (matches!(v.vtype, VertexType::EntryPoint | VertexType::ExitPoint)
                && self.vertices.contains_key(&*v.parent))
    }

    /// The state that directly contains a vertex (through a region, or on its border).
    pub fn owner_state(&self, vi: usize) -> Option<usize> {
        let v = &self.model.vertices[vi];
        if self.is_border(v) { self.vertex(&v.parent) } else { self.region_owner.get(&*v.parent).map(|&(o, _)| o) }
    }

    /// The states containing a vertex, innermost first.
    pub fn ancestors(&self, vi: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut seen = HashSet::from([self.model.vertices[vi].id.as_str()]);
        let mut o = self.owner_state(vi);
        while let Some(i) = o {
            if !seen.insert(&self.model.vertices[i].id) {
                break;
            }
            out.push(i);
            o = self.owner_state(i);
        }
        out
    }

    pub fn depth(&self, vi: usize) -> usize {
        self.ancestors(vi).len()
    }

    /// Whether a vertex is inside the state `state` (at any depth).
    pub fn is_inside(&self, vi: usize, state: &str) -> bool {
        self.ancestors(vi).into_iter().any(|a| self.model.vertices[a].id == state)
    }

    /// The color a vertex is drawn in: its own, or for an initial or history pseudostate its transition's.
    pub fn color_of(&self, vi: usize) -> Option<String> {
        let v = &self.model.vertices[vi];
        if matches!(v.vtype, VertexType::Initial | VertexType::ShallowHistory | VertexType::DeepHistory) {
            let ti = self.model.transitions.iter().position(|t| t.source == v.id)?;
            return self.layout.transitions[ti].color.clone();
        }
        self.place(vi).color.clone()
    }

    /// A state's internal transitions, listed in its compartment.
    pub fn internal_transitions(&self, vi: usize) -> Vec<usize> {
        let id = &self.model.vertices[vi].id;
        (0..self.model.transitions.len())
            .filter(|&i| {
                let t = &self.model.transitions[i];
                t.kind == TransitionKind::Internal && t.source == *id && t.target == *id
            })
            .collect()
    }

    /// The lines of a state's internal activities compartment, with the color of each.
    pub fn activity_items(&self, vi: usize) -> Vec<(String, Option<String>)> {
        let v = &self.model.vertices[vi];
        let p = self.place(vi);
        let mut out = Vec::new();
        let mut add = |text: String, key: &str| out.push((text, item_color(&p.color, &p.item_colors, key)));
        if !v.entry.is_empty() {
            add(format!("entry / {}", v.entry), "entry");
        }
        if !v.exit.is_empty() {
            add(format!("exit / {}", v.exit), "exit");
        }
        if !v.do_activity.is_empty() {
            add(format!("do / {}", v.do_activity), "do");
        }
        for d in &v.deferrable {
            add(format!("{d} / defer"), "defer");
        }
        for ti in self.internal_transitions(vi) {
            let label = transition_label(self.model, &self.model.transitions[ti]);
            let label = if label.is_empty() { "(internal)".to_string() } else { label };
            out.push((label, self.layout.transitions[ti].color.clone().or_else(|| p.color.clone())));
        }
        out
    }

    /// The internal activities as drawn: each line wrapped to the width of the state.
    pub fn activity_rows(&self, vi: usize) -> Vec<(String, Option<String>)> {
        let w = self.place(vi).w;
        self.activity_items(vi)
            .into_iter()
            .flat_map(|(line, color)| comment_lines(&line, w - 16.0).into_iter().map(move |l| (l, color.clone())))
            .collect()
    }

    /// A state's name as its name compartment shows it: the machine's top state's says that the machine is a protocol
    /// one (UML 14.4.4.1), and a submachine state's names its machine.
    pub fn title(&self, vi: usize) -> String {
        let v = &self.model.vertices[vi];
        let name = shown(&v.name);
        match v.submachine.as_deref().filter(|s| !s.is_empty()) {
            Some(s) => format!("{name} : {}", machine_label(s)),
            None if vi == TOP && self.model.kind == MachineKind::Protocol => format!("{name} «protocol»"),
            None => name.to_string(),
        }
    }

    /// Whether a state's invariant is shown under its name, in square brackets (a protocol state's, UML 14.4.4.1);
    /// another state's is shown below it, in braces.
    pub fn invariant_inside(&self, vi: usize) -> bool {
        !self.model.vertices[vi].invariant.is_empty() && self.model.kind == MachineKind::Protocol
    }

    /// Height of the name compartment plus the internal activities compartment.
    pub fn header_height(&self, vi: usize) -> f64 {
        let v = &self.model.vertices[vi];
        let mut h = NAME_HEIGHT
            + if v.stereotype.is_empty() { 0.0 } else { 12.0 }
            + if self.invariant_inside(vi) { 12.0 } else { 0.0 };
        let n = self.activity_rows(vi).len();
        if n > 0 {
            h += n as f64 * LINE_HEIGHT + 6.0;
        }
        h
    }

    /// Extents of a state's regions along its region layout, out of `total`: their own sizes, the last one taking
    /// the rest, or equal parts when some size is missing or they leave nothing for the last one.
    fn region_sizes(&self, vi: usize, total: f64) -> Vec<f64> {
        let regs = &self.model.vertices[vi].regions;
        let own: Vec<Option<f64>> =
            regs[..regs.len() - 1].iter().map(|r| self.layout.region_sizes.get(&r.id).copied()).collect();
        let sum: f64 = own.iter().map(|s| s.unwrap_or(0.0)).sum();
        if own.iter().all(|s| s.is_some_and(|s| s > 0.0)) && sum < total {
            let mut out: Vec<f64> = own.into_iter().map(|s| s.unwrap()).collect();
            out.push(total - sum);
            return out;
        }
        regs.iter().map(|_| total / regs.len() as f64).collect()
    }

    /// The areas of a state's regions.
    pub fn region_rects(&self, vi: usize) -> Vec<RegionRect> {
        let v = &self.model.vertices[vi];
        if v.regions.is_empty() {
            return Vec::new();
        }
        let b = self.rect(vi);
        let top = b.y + self.header_height(vi).min(b.h - 20.0);
        let bh = b.y + b.h - top;
        let horizontal = self.place(vi).region_layout == Some(RegionLayout::Horizontal);
        let sizes = self.region_sizes(vi, if horizontal { b.w } else { bh });
        let mut at = if horizontal { b.x } else { top };
        v.regions
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let rect = if horizontal {
                    Rect { x: at, y: top, w: sizes[i], h: bh }
                } else {
                    Rect { x: b.x, y: at, w: b.w, h: sizes[i] }
                };
                at += sizes[i];
                RegionRect { id: r.id.clone(), name: r.name.clone(), rect }
            })
            .collect()
    }

    /// Whether a transition is drawn as a line (a state's internal transitions are listed in it instead).
    pub fn is_drawn(&self, t: &Transition) -> bool {
        !(t.kind == TransitionKind::Internal
            && t.source == t.target
            && self.vertex(&t.source).is_some_and(|s| self.model.vertices[s].vtype == VertexType::State))
    }

    /// A transition whose target doesn't exist (a reference that names nothing): drawn as a short arrow ending in a
    /// marker.
    pub fn is_dangling(&self, t: &Transition) -> bool {
        self.vertex(&t.source).is_some() && self.vertex(&t.target).is_none() && t.kind != TransitionKind::Internal
    }

    /// An external or local self-transition of a state: a loop with three right angles over one of its corners, but a
    /// composite state's local one, drawn inside it (`inside_route`).
    pub fn is_loop(&self, t: &Transition) -> bool {
        if t.source != t.target || t.kind == TransitionKind::Internal {
            return false;
        }
        self.vertex(&t.source).is_some_and(|s| {
            let v = &self.model.vertices[s];
            v.vtype == VertexType::State && !(t.kind == TransitionKind::Local && !v.regions.is_empty())
        })
    }

    /// A transition drawn inside a state along its border, as UML's figure of local transitions draws them (14.2.4.9):
    /// a composite state's local transition to itself, from one of its entry points to the state itself, or a local one
    /// from the state to one of its exit points. Its bend points are its corners; without any, it goes in from the
    /// border (or the point), along it, and back out: along the bottom edge for the state to itself, towards the
    /// middle of the point's edge for a point.
    fn inside_route(&self, t: &Transition, si: usize, gi: usize, pts: &[Xy]) -> Option<Vec<Xy>> {
        let (sv, gv) = (&self.model.vertices[si], &self.model.vertices[gi]);
        let composite = |v: &Vertex| v.vtype == VertexType::State && !v.regions.is_empty();
        let local = t.kind == TransitionKind::Local;
        let self_local = si == gi && local && composite(sv);
        let from_point = sv.vtype == VertexType::EntryPoint && self.is_border(sv) && sv.parent == gv.id;
        let to_point = local && gv.vtype == VertexType::ExitPoint && self.is_border(gv) && gv.parent == sv.id;
        if !(self_local || from_point || to_point) {
            return None;
        }
        let state = if from_point { gi } else { si };
        let s = self.rect(state);
        let point = if from_point {
            Some(si)
        } else if to_point {
            Some(gi)
        } else {
            None
        };
        // The point's end, towards `towards`; the state's end, on its border nearest `near`.
        let point_end = |p: usize, towards: Xy| clip(shape_of(self.model.vertices[p].vtype), self.rect(p), towards);
        if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
            let start = if from_point { point_end(si, first) } else { border_point(s, first) };
            let end = if to_point { point_end(gi, last) } else { border_point(s, last) };
            let mut out = vec![start];
            out.extend(pts.iter().copied());
            out.push(end);
            return Some(out);
        }
        let depth = 24.0f64.min(s.h / 3.0).min(s.w / 3.0);
        let Some(p) = point else {
            let y = s.y + s.h;
            let (a, b) = (s.x + s.w * 0.3, s.x + s.w * 0.55);
            return Some(vec![Xy { x: a, y }, Xy { x: a, y: y - depth }, Xy { x: b, y: y - depth }, Xy { x: b, y }]);
        };
        // The point's edge, the way into the state from it, and the way along it, towards the edge's middle.
        let c = self.rect(p).center();
        let on = border_point(s, c);
        let vertical = on.x == s.x || on.x == s.x + s.w;
        let (nx, ny) = if vertical {
            (if on.x == s.x { 1.0 } else { -1.0 }, 0.0)
        } else {
            (0.0, if on.y == s.y { 1.0 } else { -1.0 })
        };
        let middle = s.center();
        let length = 48.0f64.min(if vertical { s.h } else { s.w } / 3.0);
        let (ux, uy) = if vertical {
            (0.0, if middle.y >= on.y { length } else { -length })
        } else {
            (if middle.x >= on.x { length } else { -length }, 0.0)
        };
        let inner = Xy { x: on.x + nx * depth, y: on.y + ny * depth };
        let along = Xy { x: inner.x + ux, y: inner.y + uy };
        let back = Xy { x: on.x + ux, y: on.y + uy };
        Some(if from_point {
            vec![point_end(p, inner), inner, along, back]
        } else {
            vec![back, along, inner, point_end(p, inner)]
        })
    }

    fn bends(&self, ti: usize) -> &[Xy] {
        self.layout.transitions[ti].bends.as_deref().unwrap_or(&[])
    }

    /// The polyline a transition is drawn along, or None when an end is missing.
    pub fn route(&self, ti: usize) -> Option<Vec<Xy>> {
        let t = &self.model.transitions[ti];
        let si = self.vertex(&t.source)?;
        let s = self.rect(si);
        let sv = &self.model.vertices[si];
        let pts = self.bends(ti);
        let Some(gi) = self.vertex(&t.target) else {
            if t.kind == TransitionKind::Internal {
                return None;
            }
            // A transition whose target doesn't exist: a short arrow ending in a marker.
            let mut bends = pts.to_vec();
            let tip = bends.pop().unwrap_or(Xy { x: s.x + s.w + 46.0, y: s.y + s.h / 2.0 });
            let mut out = vec![clip(shape_of(sv.vtype), s, *bends.first().unwrap_or(&tip))];
            out.extend(bends);
            out.push(tip);
            return Some(out);
        };
        if let Some(route) = self.inside_route(t, si, gi, pts) {
            return Some(route);
        }
        if self.is_loop(t) {
            return Some(loop_route(pts, s));
        }
        let g = self.rect(gi);
        let gv = &self.model.vertices[gi];
        if si == gi && pts.is_empty() {
            // Other self transitions: a loop over the top-right corner.
            let gap = 30.0f64.min(s.w / 3.0).max(18.0);
            let a = Xy { x: s.x + s.w * 0.72, y: s.y - gap };
            let b = Xy { x: s.x + s.w + gap, y: s.y - gap };
            let c = Xy { x: s.x + s.w + gap, y: s.y + (s.h * 0.3).min(22.0) };
            let state = sv.vtype == VertexType::State;
            let start = if state { Xy { x: a.x, y: s.y } } else { clip(shape_of(sv.vtype), s, a) };
            let end = if state { Xy { x: s.x + s.w, y: c.y } } else { clip(shape_of(sv.vtype), s, c) };
            return Some(vec![start, a, b, c, end]);
        }
        let first = pts.first().copied();
        let last = pts.last().copied();
        let (start, end);
        if self.is_inside(gi, &sv.id) {
            start = border_point(s, first.unwrap_or(g.center()));
            end = clip(shape_of(gv.vtype), g, last.unwrap_or(start));
            // UML 14.2.4.9: an external transition leaves its source's border before coming back inside; a local one
            // starts on the border, inside.
            if t.kind != TransitionKind::Local {
                let hook = outward_hook(s, start, first.unwrap_or(end));
                let mut out = vec![start];
                out.extend(hook.iter().copied());
                out.extend(pts.iter().copied());
                out.push(if pts.is_empty() { clip(shape_of(gv.vtype), g, hook[1]) } else { end });
                return Some(out);
            }
        } else if self.is_inside(si, &gv.id) {
            end = border_point(g, last.unwrap_or(s.center()));
            start = clip(shape_of(sv.vtype), s, first.unwrap_or(end));
        } else {
            start = clip(shape_of(sv.vtype), s, first.unwrap_or(g.center()));
            end = clip(shape_of(gv.vtype), g, last.unwrap_or(s.center()));
        }
        let mut out = vec![start];
        out.extend(pts.iter().copied());
        out.push(end);
        Some(out)
    }

    /// Bounds of everything drawn, including captions and transition labels.
    pub fn content_bounds(&self) -> Rect {
        let mut bounds = Bounds::default();
        self.add_drawn(|_| true, &mut |x, y| bounds.add(x, y));
        bounds.rect()
    }

    /// Bounds of what is drawn inside the machine's top state, in finite places: everything but itself, its points, and
    /// the transitions from and to them, whose bend points only count. None when there is nothing.
    pub fn inside_bounds(&self) -> Option<Rect> {
        let top = self.model.top();
        let inside = |i: usize| {
            i != TOP && !(self.is_border(&self.model.vertices[i]) && self.model.vertices[i].parent == top.id)
        };
        let mut bounds = Bounds::default();
        let mut add = |x: f64, y: f64| {
            if x.is_finite() && y.is_finite() {
                bounds.add(x, y);
            }
        };
        self.add_drawn(inside, &mut add);
        for p in (0..self.model.transitions.len()).flat_map(|ti| self.bends(ti)) {
            add(p.x, p.y);
        }
        (bounds.x1 <= bounds.x2).then(|| bounds.rect())
    }

    /// Gives `add` the corners of what is drawn of the vertices `drawn`, and of the transitions between them.
    fn add_drawn(&self, drawn: impl Fn(usize) -> bool, add: &mut impl FnMut(f64, f64)) {
        let model = self.model;
        for (i, v) in model.vertices.iter().enumerate().filter(|&(i, _)| drawn(i)) {
            let b = self.rect(i);
            add(b.x, b.y);
            let caption = (!v.invariant.is_empty() && !self.invariant_inside(i))
                || (!shown(&v.name).is_empty() && v.vtype != VertexType::State);
            add(b.x + b.w, b.y + b.h + if caption { 16.0 } else { 0.0 });
        }
        let end = |id: &str| self.vertex(id).is_none_or(&drawn);
        for (ti, t) in model.transitions.iter().enumerate().filter(|(_, t)| end(&t.source) && end(&t.target)) {
            let Some(pts) = self.route(ti) else { continue };
            for p in &pts {
                add(p.x, p.y);
            }
            let lines = transition_label_items(model, t);
            if !lines.is_empty() {
                let lp = label_pos(self.layout.transitions[ti].label, &pts);
                let w = lines.iter().map(|l| estimate_width(&l.1)).fold(f64::NEG_INFINITY, f64::max);
                let x0 = match lp.anchor {
                    Anchor::End => lp.x - w,
                    Anchor::Start => lp.x,
                    Anchor::Middle => lp.x - w / 2.0,
                };
                add(x0, label_line_y(lp, 0, lines.len()) - 12.0);
                add(x0 + w, label_line_y(lp, lines.len() - 1, lines.len()) + 4.0);
            }
        }
    }

    /// Vertices in drawing order: outer ones first, border points above their state.
    pub fn drawing_order(&self) -> Vec<usize> {
        let mut order: Vec<(usize, f64)> = (0..self.model.vertices.len())
            .map(|i| {
                let border = if self.is_border(&self.model.vertices[i]) { 0.5 } else { 0.0 };
                (i, self.depth(i) as f64 + border)
            })
            .collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        order.into_iter().map(|(i, _)| i).collect()
    }

    /// What a comment's anchors are attached to (those that name nothing, or the machine's top state, around every
    /// comment, left out), in order.
    pub fn attached(&self, vi: usize) -> Vec<Attached> {
        let model = self.model;
        let mut used = HashSet::new();
        let mut out = Vec::new();
        for a in &model.vertices[vi].anchors {
            if let Ok(node) = json::parse(a)
                && node.fields().is_some()
            {
                // A transition: under its source, by its trigger and target, then by order among identical ones.
                let text = |k: &str| node.get(k).and_then(|f| f.value.str()).unwrap_or("").to_string();
                let source = self.resolve_id(&text("source"));
                let trigger = split_events(&text("trigger")).join(", ");
                let target = node.get("target").and_then(|f| f.value.str()).map(|r| self.resolve_id(r));
                let found = model.transitions.iter().enumerate().position(|(i, x)| {
                    !used.contains(&i)
                        && x.source == source
                        && x.triggers.join(", ") == trigger
                        && match &target {
                            None => x.kind == TransitionKind::Internal,
                            Some(t) => x.kind != TransitionKind::Internal && x.target == *t,
                        }
                });
                if let Some(i) = found {
                    used.insert(i);
                    out.push(Attached::Transition(i));
                }
                continue;
            }
            if a == model.name() {
                continue;
            }
            if let Some(v) = self.resolve(a) {
                out.push(Attached::Vertex(v));
            } else if let Some((s, k)) = self.named_region(a) {
                out.push(Attached::Region(s, k));
            }
        }
        out
    }

    /// The vertex a reference names, as the model file's reader resolves it: an element by its name, a point
    /// (`owner.point`), an initial or history pseudostate (`owner.initial`); the first one when several match.
    pub fn resolve(&self, reference: &str) -> Option<usize> {
        let model = self.model;
        if !reference.contains('.') {
            return model.vertices.iter().position(|v| v.name == reference && is_element(v.vtype));
        }
        (0..model.vertices.len()).find(|&i| {
            let v = &model.vertices[i];
            (matches!(v.vtype, VertexType::Initial | VertexType::ShallowHistory | VertexType::DeepHistory)
                || self.is_border(v))
                && self.reference(i) == reference
        })
    }

    /// The id a reference names, as the model's transitions hold it: UNRESOLVED followed by the reference when it
    /// names no vertex.
    fn resolve_id(&self, reference: &str) -> String {
        match self.resolve(reference) {
            Some(v) => self.model.vertices[v].id.clone(),
            None => format!("{UNRESOLVED}{reference}"),
        }
    }

    /// A region of a state by its name.
    fn named_region(&self, name: &str) -> Option<(usize, usize)> {
        self.model
            .vertices
            .iter()
            .enumerate()
            .find_map(|(i, v)| v.regions.iter().position(|r| !r.name.is_empty() && r.name == name).map(|k| (i, k)))
    }

    /// The reference to a pseudostate or a point, as the model file writes it.
    fn reference(&self, vi: usize) -> String {
        let v = &self.model.vertices[vi];
        let key = match v.vtype {
            VertexType::Initial => "initial",
            VertexType::ShallowHistory => "history",
            VertexType::DeepHistory => "deepHistory",
            _ => {
                let owner = self.vertex(&v.parent).map(|p| self.model.vertices[p].name.as_str()).unwrap_or("");
                let name = if v.vtype == VertexType::ConnectionPointRef { &v.point_ref } else { &v.name };
                return format!("{owner}.{name}");
            }
        };
        // The owner of a region's pseudostates: the region when it is named (always, when there are several), else
        // its state.
        let owner = self.region_owner.get(&*v.parent).map(|&(s, k)| {
            let st = &self.model.vertices[s];
            let named = st.regions.len() > 1 || !st.regions[k].name.is_empty();
            if named { st.regions[k].name.as_str() } else { st.name.as_str() }
        });
        format!("{}.{key}", owner.unwrap_or(""))
    }

    /// The dashed lines (from, to) linking a comment to what it is attached to.
    pub fn anchor_lines(&self, vi: usize) -> Vec<(Xy, Xy)> {
        let comment = self.rect(vi);
        let comment_shape = shape_of(VertexType::Comment);
        let mut out = Vec::new();
        for a in self.attached(vi) {
            // An internal transition listed in its state: the line goes to the state; a region: to its area.
            let target: Option<(Shape, Rect)> = match a {
                Attached::Vertex(v) => Some((shape_of(self.model.vertices[v].vtype), self.rect(v))),
                Attached::Region(s, k) => self.region_rects(s).get(k).map(|r| (Shape::Rect, r.rect)),
                Attached::Transition(ti) => {
                    let t = &self.model.transitions[ti];
                    self.vertex(&t.source)
                        .filter(|&s| {
                            t.kind == TransitionKind::Internal
                                && t.source == t.target
                                && self.model.vertices[s].vtype == VertexType::State
                        })
                        .map(|s| (Shape::Rect, self.rect(s)))
                }
            };
            let p = match (target, a) {
                (Some((_, r)), _) => r.center(),
                (None, Attached::Transition(ti)) => match self.route(ti) {
                    Some(pts) => polyline_mid(&pts).0,
                    None => continue,
                },
                _ => continue,
            };
            let from = clip(comment_shape, comment, p);
            let to = match target {
                Some((shape, r)) => clip(shape, r, from),
                None => p,
            };
            out.push((from, to));
        }
        out
    }

    /// Whether a connection point reference is an exit.
    pub fn is_exit_ref(&self, vi: usize) -> bool {
        let v = &self.model.vertices[vi];
        v.vtype == VertexType::ConnectionPointRef && v.point_kind == PointKind::Exit
    }
}

/// The kinds of the items of `elements`, which a reference names by their names alone.
fn is_element(t: VertexType) -> bool {
    matches!(
        t,
        VertexType::State
            | VertexType::Choice
            | VertexType::Junction
            | VertexType::Fork
            | VertexType::Join
            | VertexType::Final
            | VertexType::Terminate
            | VertexType::Comment
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Rect,
    Diamond,
    Circle,
}

pub fn shape_of(t: VertexType) -> Shape {
    match t {
        VertexType::State | VertexType::Comment | VertexType::Fork | VertexType::Join => Shape::Rect,
        VertexType::Choice => Shape::Diamond,
        _ => Shape::Circle,
    }
}

/// Nearest point on the border of a box.
pub fn border_point(s: Rect, p: Xy) -> Xy {
    let x = clamp(p.x, s.x, s.x + s.w);
    let y = clamp(p.y, s.y, s.y + s.h);
    let d0 = (x - s.x).abs();
    let d1 = (s.x + s.w - x).abs();
    let d2 = (y - s.y).abs();
    let d3 = (s.y + s.h - y).abs();
    let m = d0.min(d1).min(d2.min(d3));
    if m == d0 {
        Xy { x: s.x, y }
    } else if m == d1 {
        Xy { x: s.x + s.w, y }
    } else if m == d2 {
        Xy { x, y: s.y }
    } else {
        Xy { x, y: s.y + s.h }
    }
}

/// Point where the ray from the center of a shape towards `p` leaves its outline.
pub fn clip(shape: Shape, v: Rect, p: Xy) -> Xy {
    let c = v.center();
    let dx = p.x - c.x;
    let dy = p.y - c.y;
    if dx == 0.0 && dy == 0.0 {
        return c;
    }
    let t = match shape {
        Shape::Circle => {
            let d = (dx * dx + dy * dy).sqrt();
            let r = v.w.min(v.h) / 2.0;
            return Xy { x: c.x + dx / d * r, y: c.y + dy / d * r };
        }
        Shape::Diamond => 1.0 / (dx.abs() / (v.w / 2.0) + dy.abs() / (v.h / 2.0)),
        Shape::Rect => {
            let tx = if dx != 0.0 { v.w / 2.0 / dx.abs() } else { f64::INFINITY };
            let ty = if dy != 0.0 { v.h / 2.0 / dy.abs() } else { f64::INFINITY };
            tx.min(ty)
        }
    };
    Xy { x: c.x + dx * t, y: c.y + dy * t }
}

/// A state's self-transition loop: the state's corner it goes over (`right`, `below`), its far corner (`cx`, `cy`),
/// and where it meets the state's top or bottom edge (`hx`) and its side (`vy`).
#[derive(Debug, Clone, Copy)]
struct LoopFrame {
    right: bool,
    below: bool,
    cx: f64,
    cy: f64,
    hx: f64,
    vy: f64,
}

impl LoopFrame {
    /// Whether the loop starts on the state's top or bottom edge: clockwise over its top-right or bottom-left corner.
    fn starts_on_top_or_bottom(&self) -> bool {
        self.right != self.below
    }

    /// The loop's three corners, in the order it is drawn.
    fn corners(&self) -> Vec<Xy> {
        let h = Xy { x: self.hx, y: self.cy };
        let far = Xy { x: self.cx, y: self.cy };
        let v = Xy { x: self.cx, y: self.vy };
        if self.starts_on_top_or_bottom() { vec![h, far, v] } else { vec![v, far, h] }
    }
}

/// The loop of a state's self-transition. Its bend points are its three corners, or only its far corner, or none for
/// the default loop over the top-right corner. The far corner's quadrant around the state's center picks the state's
/// corner.
fn loop_frame(pts: &[Xy], s: Rect) -> LoopFrame {
    let gap = 30.0f64.min(s.w / 3.0).max(18.0);
    let far = if pts.len() == 1 || pts.len() == 3 {
        pts[(pts.len() - 1) / 2]
    } else {
        Xy { x: s.x + s.w + gap, y: s.y - gap }
    };
    let right = far.x >= s.x + s.w / 2.0;
    let below = far.y > s.y + s.h / 2.0;
    let mut f = LoopFrame {
        right,
        below,
        cx: far.x,
        cy: far.y,
        hx: if right { s.x + s.w * 0.72 } else { s.x + s.w * 0.28 },
        vy: if below { s.y + s.h - (s.h * 0.3).min(22.0) } else { s.y + (s.h * 0.3).min(22.0) },
    };
    if pts.len() == 3 {
        let top = f.starts_on_top_or_bottom();
        f.hx = (if top { pts[0] } else { pts[2] }).x;
        f.vy = (if top { pts[2] } else { pts[0] }).y;
    }
    clamp_loop(f, s)
}

/// Keeps a loop's far corner outside the state, and its ends on the state's edges away from the corner it goes over.
fn clamp_loop(f: LoopFrame, s: Rect) -> LoopFrame {
    LoopFrame {
        right: f.right,
        below: f.below,
        cx: if f.right { f.cx.max(s.x + s.w + LOOP_MIN_GAP) } else { f.cx.min(s.x - LOOP_MIN_GAP) },
        cy: if f.below { f.cy.max(s.y + s.h + LOOP_MIN_GAP) } else { f.cy.min(s.y - LOOP_MIN_GAP) },
        hx: if f.right {
            clamp(f.hx, s.x, s.x + s.w - LOOP_MIN_GAP)
        } else {
            clamp(f.hx, s.x + LOOP_MIN_GAP, s.x + s.w)
        },
        vy: if f.below {
            clamp(f.vy, s.y, s.y + s.h - LOOP_MIN_GAP)
        } else {
            clamp(f.vy, s.y + LOOP_MIN_GAP, s.y + s.h)
        },
    }
}

/// Points of a state's self-transition loop, clockwise around the state's corner.
fn loop_route(pts: &[Xy], s: Rect) -> Vec<Xy> {
    let f = loop_frame(pts, s);
    let on_top_or_bottom = Xy { x: f.hx, y: if f.below { s.y + s.h } else { s.y } };
    let on_side = Xy { x: if f.right { s.x + s.w } else { s.x }, y: f.vy };
    let mut out = Vec::new();
    if f.starts_on_top_or_bottom() {
        out.push(on_top_or_bottom);
        out.extend(f.corners());
        out.push(on_side);
    } else {
        out.push(on_side);
        out.extend(f.corners());
        out.push(on_top_or_bottom);
    }
    out
}

/// The two corners of an external transition from a composite state `s` to what it contains: out of the border at
/// `start`, then along it towards `next` (the next point inside), from where it goes back in.
fn outward_hook(s: Rect, start: Xy, next: Xy) -> [Xy; 2] {
    let vertical = start.x == s.x || start.x == s.x + s.w;
    let ox = if vertical { if start.x == s.x { -1.0 } else { 1.0 } } else { 0.0 };
    let oy = if vertical {
        0.0
    } else if start.y == s.y {
        -1.0
    } else {
        1.0
    };
    let ax = if vertical {
        0.0
    } else if next.x >= start.x {
        1.0
    } else {
        -1.0
    };
    let ay = if vertical { if next.y >= start.y { 1.0 } else { -1.0 } } else { 0.0 };
    let a = Xy { x: start.x + ox * HOOK, y: start.y + oy * HOOK };
    [a, Xy { x: a.x + ax * HOOK, y: a.y + ay * HOOK }]
}

/// Point halfway along a polyline, with the direction (dx, dy) of the segment it is on.
pub fn polyline_mid(pts: &[Xy]) -> (Xy, f64, f64) {
    let total: f64 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
    let mut half = total / 2.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = dist(a, b);
        if len >= half && len > 0.0 {
            let k = half / len;
            return (Xy { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k }, b.x - a.x, b.y - a.y);
        }
        half -= len;
    }
    (pts[0], 1.0, 0.0)
}

/// A label's place and alignment: beside the middle of the line, above it or to its left, moved by `offset`.
pub fn label_pos(offset: Option<Xy>, pts: &[Xy]) -> LabelPlacement {
    let (m, dx, dy) = polyline_mid(pts);
    let off = offset.unwrap_or(Xy { x: 0.0, y: 0.0 });
    let mut len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        len = 1.0;
    }
    let mut nx = -dy / len;
    let mut ny = dx / len;
    if ny > 0.2 || (ny.abs() <= 0.2 && nx > 0.0) {
        nx = -nx;
        ny = -ny;
    }
    let anchor = if nx < -0.5 {
        Anchor::End
    } else if nx > 0.5 {
        Anchor::Start
    } else {
        Anchor::Middle
    };
    LabelPlacement {
        x: m.x + nx * 6.0 + off.x,
        y: m.y + ny * 6.0 + off.y + if ny < -0.5 { -2.0 } else { 4.0 },
        anchor,
        up: ny < -0.5,
    }
}

/// Baseline of line `i` of a label of `count` stacked lines.
pub fn label_line_y(lp: LabelPlacement, i: usize, count: usize) -> f64 {
    lp.y + (i as f64 - if lp.up { (count - 1) as f64 } else { 0.0 }) * LABEL_LINE_HEIGHT
}
