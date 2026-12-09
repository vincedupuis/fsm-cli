//! A state machine that passed validation, as the code model reads it. Only `validation::validate` builds one, for a
//! machine without errors: its references are resolved to indices, its texts parsed, every vertex holds the
//! transitions a compound transition reaching it goes on through, and every transition its route: the states and
//! regions taking it exits and enters. The code model translates it without looking up a reference, parsing a text,
//! deciding where a compound transition goes or working out what it exits and enters: whatever it holds is valid.

use crate::expressions::Condition;
use crate::model::{FsmModel, ModelIndex, TransitionKind, VertexType};

pub struct Checked {
    /// The machine as read.
    pub model: FsmModel,
    /// What each vertex of `model.vertices` holds, by index.
    pub vertices: Vec<CheckedVertex>,
    /// What each transition of `model.transitions` holds, by index.
    pub transitions: Vec<CheckedTransition>,
}

pub struct CheckedVertex {
    /// The state directly containing it, through one of its regions or on its border; None at the top level.
    pub owner: Option<usize>,
    /// The transitions leaving it, in the file's order (indices in `transitions`).
    pub outgoing: Vec<usize>,
    /// The transitions entering it, in the file's order.
    pub incoming: Vec<usize>,
    /// The transitions a compound transition reaching it goes on through (UML 14.2.3.8.4), in the file's order: none
    /// where it ends (`validation::goes_on`).
    pub next: Vec<usize>,
    /// A state's behaviors: the calls of its entry, exit and do activity, and its invariant.
    pub entry: Vec<String>,
    pub exit: Vec<String>,
    pub activities: Vec<String>,
    pub invariant: Option<Condition>,
    /// For a fork, an entry point of a state and a join, whose transitions are taken together: their route (for an
    /// entry point, its `enters` only, the regions of its state, entered after the state and the transitions' effects).
    /// Empty for other vertices.
    pub route: Route,
}

pub struct CheckedTransition {
    pub source: usize,
    /// Its source for an internal transition.
    pub target: usize,
    /// It is `else`: taken when no other branch's condition holds.
    pub is_else: bool,
    /// The condition selecting it (`ModelIndex::selector`): its guard, or a protocol branch's precondition. None
    /// without one, and for `else`.
    pub selector: Option<Condition>,
    /// The precondition of a protocol transition leaving a state on an event, checked when it fires (a protocol
    /// violation when false). Any other precondition selects its transition: it is `selector`.
    pub precondition: Option<Condition>,
    pub postcondition: Option<Condition>,
    /// The calls of its effect.
    pub action: Vec<String>,
    /// Taking it from its source. Transitions taken together (leaving a fork or an entry point of a state, entering a
    /// join) follow their vertex's route instead (`CheckedVertex::route`).
    pub route: Route,
}

/// What taking a transition exits and enters, in UML order (14.2.3.8.3, 14.2.4.9): exits, its effect, the exit point's
/// owner, entries.
#[derive(Default)]
pub struct Route {
    /// The innermost region holding where it starts and where it goes, or the region of its source a local transition
    /// stays in; None for the machine's top-level regions together.
    pub domain: Option<String>,
    /// Exited before the effect.
    pub exits: Exits,
    /// Exited after the effect: the owner of the exit point it goes to from inside it (UML 14.2.3.4.6).
    pub exits_after: Option<usize>,
    /// Entered after the effect: regions in order, with what is entered in each.
    pub enters: Vec<(String, Entered)>,
}

pub enum Exits {
    /// These states, with everything active inside them. None when it starts at a pseudostate directly in its domain,
    /// or inside a state already exited.
    States(Vec<usize>),
    /// These regions, with everything active in them: the machine's top-level regions, the region of its source a
    /// local transition stays in, every region of its source for a local transition to the source's own exit point.
    Regions(Vec<String>),
}

impl Default for Exits {
    fn default() -> Exits {
        Exits::States(Vec::new())
    }
}

/// What entering a region enters.
pub enum Entered {
    /// The region starts by default.
    Default,
    /// The compound transition arrives at this vertex, directly in the region.
    At(usize),
    /// This state, on the way to the targets, then each of its regions in order.
    State(usize, Vec<(String, Entered)>),
}

/// Works out routes over the machine's tree. A route it can't work out (a target outside the regions it would enter)
/// is `Err`: validation reports it.
pub(crate) struct Router<'a, 'm> {
    pub ix: &'a ModelIndex<'m>,
}

impl<'m> Router<'_, 'm> {
    fn top(&self) -> Vec<&'m str> {
        self.ix.model.regions.iter().map(|r| r.id.as_str()).collect()
    }

    /// A state or final state, not on a border.
    pub fn is_state(&self, v: usize) -> bool {
        matches!(self.ix.v(v).vtype, VertexType::State | VertexType::Final) && !self.ix.is_border(v)
    }

    /// The region `v` sits in: its owner's for a point on a state's border.
    fn region_of(&self, v: usize) -> &'m str {
        match self.ix.owner_state(v) {
            Some(o) if self.ix.is_border(v) => &self.ix.v(o).parent,
            _ => &self.ix.v(v).parent,
        }
    }

    /// The regions holding `v`, outermost first.
    fn chain(&self, v: usize) -> Vec<&'m str> {
        let mut out = Vec::new();
        let mut r = Some(self.region_of(v));
        while let Some(region) = r {
            if out.contains(&region) {
                break;
            }
            out.insert(0, region);
            r = self.ix.region_owner(region).flatten().map(|o| self.region_of(o));
        }
        out
    }

    /// The innermost region holding all of `vs`; None when they are in different top-level regions.
    fn common_region(&self, vs: &[usize]) -> Option<&'m str> {
        let chains: Vec<Vec<&str>> = vs.iter().map(|&v| self.chain(v)).collect();
        let first = chains.first()?;
        let mut common = None;
        for (i, &r) in first.iter().enumerate() {
            if !chains.iter().all(|c| c.get(i) == Some(&r)) {
                break;
            }
            common = Some(r);
        }
        common
    }

    /// The vertex directly in `region` (in a top-level region, for None) on the way to `v`: `v` or a state around it.
    fn child_on_path(&self, v: usize, region: Option<&str>) -> Result<usize, ()> {
        let top = self.top();
        std::iter::once(v)
            .chain(self.ix.ancestors(v))
            .find(|&x| {
                let r = self.region_of(x);
                region.map_or(top.contains(&r), |region| r == region)
            })
            .ok_or(())
    }

    /// What a transition from `pos` exits up to `domain`.
    fn exits_from(&self, pos: usize, domain: Option<&str>) -> Result<Exits, ()> {
        let Some(domain) = domain else {
            return Ok(Exits::Regions(self.top().into_iter().map(String::from).collect()));
        };
        let root = self.child_on_path(pos, Some(domain))?;
        Ok(Exits::States(if self.is_state(root) { vec![root] } else { Vec::new() }))
    }

    /// Entering `region` so that every target is entered.
    fn entered(&self, region: &str, targets: &[usize]) -> Result<Entered, ()> {
        let Some(&first) = targets.first() else { return Ok(Entered::Default) };
        if let Some(&t) = targets.iter().find(|&&t| self.region_of(t) == region) {
            // Two targets in one region would be two active vertices in it.
            return if targets.len() == 1 { Ok(Entered::At(t)) } else { Err(()) };
        }
        let state = self.child_on_path(first, Some(region))?;
        let mut placed = 0;
        let mut regions = Vec::new();
        for r in &self.ix.v(state).regions {
            let inside: Vec<usize> =
                targets.iter().copied().filter(|&t| self.chain(t).contains(&r.id.as_str())).collect();
            placed += inside.len();
            regions.push((r.id.clone(), self.entered(&r.id, &inside)?));
        }
        if placed == targets.len() { Ok(Entered::State(state, regions)) } else { Err(()) }
    }

    /// Entering `domain` (the machine's top-level regions, for None) so that every target is entered.
    fn enter_domain(&self, domain: Option<&str>, targets: &[usize]) -> Result<Vec<(String, Entered)>, ()> {
        if let Some(domain) = domain {
            return Ok(vec![(domain.to_string(), self.entered(domain, targets)?)]);
        }
        let mut out = Vec::new();
        for r in self.top() {
            let inside: Vec<usize> = targets.iter().copied().filter(|&t| self.chain(t).first() == Some(&r)).collect();
            out.push((r.to_string(), self.entered(r, &inside)?));
        }
        Ok(out)
    }

    /// Taking transition `t` from its source (`CheckedTransition::route`).
    pub fn transition(&self, t: usize) -> Result<Route, ()> {
        let tx = &self.ix.model.transitions[t];
        let s = self.ix.vertex(&tx.source).ok_or(())?;
        let g = self.ix.vertex(&tx.target).ok_or(())?;
        let (sv, gv) = (self.ix.v(s), self.ix.v(g));
        if tx.kind == TransitionKind::Internal {
            return Ok(Route { domain: Some(self.region_of(s).to_string()), ..Route::default() });
        }
        // From the machine's own entry point, the machine is entered: only the top-level region of the target.
        if sv.vtype == VertexType::EntryPoint && !self.ix.is_border(s) {
            let top = *self.chain(g).first().ok_or(())?;
            let enters = vec![(top.to_string(), self.entered(top, &[g])?)];
            return Ok(Route { domain: Some(top.to_string()), enters, ..Route::default() });
        }
        let owner = |v: usize| self.ix.owner_state(v);
        // From an entry point of a state, its transitions are taken together (`entry_point`); to the state itself or one
        // of its exit points, they stay on its border.
        if sv.vtype == VertexType::EntryPoint
            && let Some(o) = owner(s).filter(|_| self.ix.is_border(s))
            && (g == o || (gv.vtype == VertexType::ExitPoint && owner(g) == Some(o)))
        {
            return Ok(Route { domain: Some(self.region_of(o).to_string()), ..Route::default() });
        }
        // A local transition stays in the region of its source holding its target; to its source's own exit point, it
        // leaves the source there, as from inside it; to the source itself, it leaves every region of the source and
        // enters them again by default, without leaving the source.
        let local = tx.kind == TransitionKind::Local;
        if local && g == s && self.is_state(s) && !sv.regions.is_empty() {
            let regions: Vec<String> = sv.regions.iter().map(|r| r.id.clone()).collect();
            return Ok(Route {
                domain: regions.first().cloned(),
                exits: Exits::Regions(regions.clone()),
                exits_after: None,
                enters: regions.into_iter().map(|r| (r, Entered::Default)).collect(),
            });
        }
        let own_exit_point = local && gv.vtype == VertexType::ExitPoint && owner(g) == Some(s);
        if local && self.is_state(s) && !sv.regions.is_empty() && self.ix.is_inside(g, &sv.id) && !own_exit_point {
            let chain = self.chain(g);
            let region = sv.regions.iter().find(|r| chain.contains(&r.id.as_str())).ok_or(())?.id.as_str();
            return Ok(Route {
                domain: Some(region.to_string()),
                exits: Exits::Regions(vec![region.to_string()]),
                exits_after: None,
                enters: vec![(region.to_string(), self.entered(region, &[g])?)],
            });
        }
        let domain = self.common_region(&[s, g]);
        // Into an exit point of a state around its source, or of its source itself by a local transition: the states
        // inside it are left, the effect runs, then the state itself is exited (UML 14.2.3.4.6).
        if gv.vtype == VertexType::ExitPoint
            && let Some(o) = owner(g)
            && (own_exit_point || self.ix.is_inside(s, &self.ix.v(o).id))
        {
            let exits = if own_exit_point {
                Exits::Regions(sv.regions.iter().map(|r| r.id.clone()).collect())
            } else {
                self.exits_from(s, Some(self.ix.region_within(s, Some(o)).ok_or(())?))?
            };
            let enters = self.enter_domain(domain, &[g])?;
            return Ok(Route { domain: domain.map(String::from), exits, exits_after: Some(o), enters });
        }
        Ok(Route {
            domain: domain.map(String::from),
            exits: self.exits_from(s, domain)?,
            exits_after: None,
            enters: self.enter_domain(domain, &[g])?,
        })
    }

    /// A fork `v` going on to `targets` together: what is around the fork up to the region holding them all is exited.
    pub fn fork(&self, v: usize, targets: &[usize]) -> Result<Route, ()> {
        let ends: Vec<usize> = std::iter::once(v).chain(targets.iter().copied()).collect();
        let domain = self.common_region(&ends);
        Ok(Route {
            domain: domain.map(String::from),
            exits: self.exits_from(v, domain)?,
            exits_after: None,
            enters: self.enter_domain(domain, targets)?,
        })
    }

    /// An entry point `v` of a state going on to `targets` together: the regions of its state. A target that is the
    /// state itself enters none of them (they start by default); one of its exit points leaves it at once, entering
    /// none (it is then the only target).
    pub fn entry_point(&self, v: usize, targets: &[usize]) -> Result<Route, ()> {
        let owner = self.ix.owner_state(v).ok_or(())?;
        let domain = Some(self.region_of(owner).to_string());
        if targets.iter().any(|&t| self.ix.v(t).vtype == VertexType::ExitPoint && self.ix.owner_state(t) == Some(owner))
        {
            return if targets.len() == 1 { Ok(Route { domain, ..Route::default() }) } else { Err(()) };
        }
        let targets: Vec<usize> = targets.iter().copied().filter(|&t| t != owner).collect();
        let mut placed = 0;
        let mut enters = Vec::new();
        for r in &self.ix.v(owner).regions {
            let inside: Vec<usize> =
                targets.iter().copied().filter(|&t| self.chain(t).contains(&r.id.as_str())).collect();
            placed += inside.len();
            enters.push((r.id.clone(), self.entered(&r.id, &inside)?));
        }
        if placed != targets.len() {
            return Err(());
        }
        Ok(Route { domain, enters, ..Route::default() })
    }

    /// A join `v` from the states `sources` to `target`: each source's state directly in the region holding them all
    /// is exited.
    pub fn join(&self, sources: &[usize], target: Option<usize>) -> Result<Route, ()> {
        let ends: Vec<usize> = sources.iter().copied().chain(target).collect();
        let domain = self.common_region(&ends);
        let exits = match domain {
            None => self.exits_from(sources.first().copied().ok_or(())?, None)?,
            Some(d) => {
                let mut states = Vec::new();
                for &s in sources {
                    let root = self.child_on_path(s, Some(d))?;
                    if self.is_state(root) && !states.contains(&root) {
                        states.push(root);
                    }
                }
                Exits::States(states)
            }
        };
        let enters = match target {
            Some(g) => self.enter_domain(domain, &[g])?,
            None => Vec::new(),
        };
        Ok(Route { domain: domain.map(String::from), exits, exits_after: None, enters })
    }
}
