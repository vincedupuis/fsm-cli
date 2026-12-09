# UML constraints

What UML 2.5.1 (chapter 14) requires of a state machine's structure, rule by rule, with the test cases that show `fsm`
refusing a machine that breaks it: the 47 OCL constraints of 14.5 (Classifier Descriptions), then the rules that only the
text of 14.2 and 14.4 states. What a machine does when it runs is a matter for the generated code, not this list.

Each `###` heading is a constraint, with its section of the specification, followed by its statement in the
specification and a line saying how `fsm` keeps it:

- `Checked:` the validator reports a machine that breaks it;
- `Format:` the `.fsm` format can't express a machine that breaks it (the reader refuses the field, or there is no place to
  write it);
- `Not supported:` the constraint is about something `fsm` doesn't have.

Then, as `` - `<folder>/<File>.fsm`: <message> ``, the problems of `tests/cases` that show it: an error that folder's
`expected.json` gives that file, with that message. A `Checked:` constraint has one or more; a `Format:` one has them
where the reader refuses something. `tests/cases.rs` (`uml_constraints`) fails when a constraint has no such line, names a
problem `expected.json` doesn't have, or when the first section doesn't list 47 constraints. A rule of the specification
that isn't here is a hole: add it, with its case.

## OCL constraints (14.5)

### ConnectionPointReference::exit_pseudostates (14.5.1.6)
The exit Pseudostates must be Pseudostates with kind exitPoint.
Checked: an exit reference must name an exit point of the submachine.
- `submachines/Kinds.fsm`: 'again' is an entry point of 'Sub', but it is referenced as an exit point.

### ConnectionPointReference::entry_pseudostates (14.5.1.6)
The entry Pseudostates must be Pseudostates with kind entryPoint.
Checked: an entry reference must name an entry point of the submachine.
- `submachines/Main.fsm`: 'quit' is an exit point of 'Sub', but it is referenced as an entry point.

### FinalState::no_exit_behavior (14.5.2.5)
A FinalState has no exit Behavior.
Format: a final state has no `exit` field.
- `shape/Unknown.fsm`: Unknown field 'exit' in a final state.

### FinalState::no_outgoing_transitions (14.5.2.5)
A FinalState cannot have any outgoing Transitions.
Format: a final state has no `transitions` field.
- `shape/Unknown.fsm`: Unknown field 'transitions' in a final state.

### FinalState::no_regions (14.5.2.5)
A FinalState cannot have Regions.
Format: a final state has no region fields.
- `shape/Unknown.fsm`: Unknown field 'elements' in a final state.

### FinalState::cannot_reference_submachine (14.5.2.5)
A FinalState cannot reference a submachine.
Format: a final state has no `submachine` field.
- `shape/Unknown.fsm`: Unknown field 'submachine' in a final state.

### FinalState::no_entry_behavior (14.5.2.5)
A FinalState has no entry Behavior.
Format: a final state has no `entry` field.
- `shape/Unknown.fsm`: Unknown field 'entry' in a final state.

### FinalState::no_state_behavior (14.5.2.5)
A FinalState has no state (doActivity) Behavior.
Format: a final state has no `do` field.
- `shape/Unknown.fsm`: Unknown field 'do' in a final state.

### ProtocolStateMachine::classifier_context (14.5.4.5)
A ProtocolStateMachine must only have a Classifier context, not a BehavioralFeature context.
Checked: a protocol machine needs a context, a classifier's name; a machine can't be the method of an operation.
- `rules/ProtocolContext.fsm`: A protocol state machine needs a context: the name of the classifier whose calls it describes.

### ProtocolStateMachine::deep_or_shallow_history (14.5.4.5)
ProtocolStateMachines cannot have deep or shallow history Pseudostates.
Checked:
- `rules/Protocol.fsm`: A protocol state machine cannot have history pseudostates.

### ProtocolStateMachine::entry_exit_do (14.5.4.5)
The states of a ProtocolStateMachine cannot have entry, exit, or do activity Behaviors.
Checked:
- `rules/Protocol.fsm`: States of a protocol state machine cannot have entry/exit/do behaviors ('A').

### ProtocolStateMachine::protocol_transitions (14.5.4.5)
All Transitions of a ProtocolStateMachine must be ProtocolTransitions.
Format: every transition of a machine of type `"protocol"` is a protocol transition; there is no other kind to write.

### ProtocolTransition::refers_to_operation (14.5.5.6)
If a ProtocolTransition refers to an Operation, then that Operation should apply to the context Classifier of the
StateMachine of the ProtocolTransition.
Not supported: the context is only a name, without operations; triggers are event names.

### ProtocolTransition::associated_actions (14.5.5.6)
A ProtocolTransition never has associated Behaviors.
Checked:
- `rules/Protocol.fsm`: Protocol transitions cannot have actions.

### ProtocolTransition::belongs_to_psm (14.5.5.6)
A ProtocolTransition always belongs to a ProtocolStateMachine.
Checked: preconditions and postconditions, which make a transition a protocol transition, only in a protocol machine.
- `rules/Text.fsm`: Preconditions and postconditions only apply to protocol state machines.

### Pseudostate::transitions_outgoing (14.5.6.7)
All transitions outgoing a fork vertex must target states in different regions of an orthogonal state.
Checked: every two targets are in different regions of the innermost state (or machine) containing both.
- `rules/Pseudostates.fsm`: The targets of a fork must be in different orthogonal regions.
- `rules/Forks.fsm`: The targets of a fork must be in different orthogonal regions.

### Pseudostate::choice_vertex (14.5.6.7)
In a complete statemachine, a choice Vertex must have at least one incoming and one outgoing Transition.
Checked:
- `rules/Pseudostates.fsm`: A choice must have at least one incoming transition.
- `rules/Pseudostates.fsm`: A choice must have at least one outgoing transition.

### Pseudostate::outgoing_from_initial (14.5.6.7)
The outgoing Transition from an initial vertex may have a behavior, but not a trigger or a guard.
Format: `initial` has a `target` and an `action`, nothing else.
- `shape/Unknown.fsm`: Unknown field 'trigger' in 'initial'.
- `shape/Unknown.fsm`: Unknown field 'guard' in 'initial'.

### Pseudostate::join_vertex (14.5.6.7)
In a complete StateMachine, a join Vertex must have at least two incoming Transitions and exactly one outgoing
Transition.
Checked:
- `rules/Counts.fsm`: A join must have at least two incoming transitions.
- `rules/Pseudostates.fsm`: A join must have exactly one outgoing transition.

### Pseudostate::junction_vertex (14.5.6.7)
In a complete StateMachine, a junction Vertex must have at least one incoming and one outgoing Transition.
Checked:
- `rules/Counts.fsm`: A junction must have at least one incoming transition.
- `rules/Counts.fsm`: A junction must have at least one outgoing transition.

### Pseudostate::history_vertices (14.5.6.7)
History Vertices can have at most one outgoing Transition.
Format: `history` and `deepHistory` hold one default transition, a `target` and an `action`.

### Pseudostate::initial_vertex (14.5.6.7)
An initial Vertex can have at most one outgoing Transition.
Format: `initial` holds one transition, a `target` and an `action`.

### Pseudostate::fork_vertex (14.5.6.7)
In a complete StateMachine, a fork Vertex must have at least two outgoing Transitions and exactly one incoming
Transition.
Checked:
- `rules/Pseudostates.fsm`: A fork must have exactly one incoming transition.
- `rules/Pseudostates.fsm`: A fork must have at least two outgoing transitions.

### Pseudostate::transitions_incoming (14.5.6.7)
All Transitions incoming a join Vertex must originate in different Regions of an orthogonal State.
Checked: every two sources are in different regions of the innermost state (or machine) containing both.
- `rules/Pseudostates.fsm`: The sources of a join must be in different orthogonal regions.
- `rules/Forks.fsm`: The sources of a join must be in different orthogonal regions.

### Region::deep_history_vertex (14.5.8.6)
A Region can have at most one deep history Vertex.
Format: a region has one `deepHistory` field, and a field can't be given twice.
- `shape/TwiceField.fsm`: Field 'name' is given twice.

### Region::shallow_history_vertex (14.5.8.6)
A Region can have at most one shallow history Vertex.
Format: a region has one `history` field, and a field can't be given twice.
- `shape/TwiceField.fsm`: Field 'name' is given twice.

### Region::owned (14.5.8.6)
If a Region is owned by a StateMachine, then it cannot also be owned by a State and vice versa.
Format: a region is written inside its owner, the machine or one state.

### Region::initial_vertex (14.5.8.6)
A Region can have at most one initial Vertex.
Format: a region has one `initial` field, and a field can't be given twice.
- `shape/TwiceField.fsm`: Field 'name' is given twice.

### State::entry_or_exit (14.5.9.8)
Only entry or exit Pseudostates can serve as connection points.
Format: a point's type is `"entryPoint"` or `"exitPoint"`.
- `shape/Values.fsm`: Field 'type' must be "entryPoint" or "exitPoint".

### State::submachine_states (14.5.9.8)
Only submachine States can have connection point references.
Format: the points of a state with a `submachine` are its connection point references; those of any other state are its
own entry and exit points.

### State::composite_states (14.5.9.8)
Only composite States can have entry or exit Pseudostates defined.
Checked:
- `rules/Points.fsm`: Only composite states can have entry/exit points; add a region to 'Simple'.

### State::destinations_or_sources_of_transitions (14.5.9.8)
The connection point references used as destinations/sources of Transitions associated with a submachine State must be
defined as entry/exit points in the submachine StateMachine.
Checked:
- `submachines/Main.fsm`: 'Sub' has no entry or exit point named 'nothere'.

### State::submachine_or_regions (14.5.9.8)
A State is not allowed to have both a submachine and Regions.
Checked:
- `submachines/Main.fsm`: Submachine state 'Both' cannot also own regions.

### StateMachine::connection_points (14.5.10.7)
The connection points of a StateMachine are Pseudostates of kind entry point or exit point.
Format: a point's type is `"entryPoint"` or `"exitPoint"`.
- `shape/Values.fsm`: Field 'type' must be "entryPoint" or "exitPoint".

### StateMachine::classifier_context (14.5.10.7)
The Classifier context of a StateMachine cannot be an Interface.
Not supported: the context is only a name, without a kind of classifier.

### StateMachine::method (14.5.10.7)
A StateMachine as the method for a BehavioralFeature cannot have entry/exit connection points.
Not supported: a machine can't be the method of an operation or a reception.

### StateMachine::context_classifier (14.5.10.7)
The context Classifier of the method StateMachine of a BehavioralFeature must be the Classifier that owns the
BehavioralFeature.
Not supported: a machine can't be the method of an operation or a reception.

### Transition::state_is_external (14.5.11.8)
A Transition with kind external can source any Vertex except entry points.
Checked:
- `rules/Points.fsm`: Transitions leaving an entry point must be local.

### Transition::join_segment_guards (14.5.11.8)
A join segment must not have Guards or Triggers.
Checked:
- `rules/Pseudostates.fsm`: Transitions entering a join cannot have guards or triggers.

### Transition::state_is_internal (14.5.11.8)
A Transition with kind internal must have a State as its source, and its source and target must be equal.
Checked: an internal transition has no target, and leaves a state.
- `rules/Transitions.fsm`: An internal transition must start and end on the same state.
- `shape/Transitions.fsm`: An internal transition has no 'target'.

### Transition::outgoing_pseudostates (14.5.11.8)
Transitions outgoing Pseudostates may not have a Trigger.
Checked:
- `rules/Transitions.fsm`: Transitions leaving a pseudostate cannot have triggers (from 'choice1*').

### Transition::join_segment_state (14.5.11.8)
A join segment must always originate from a State.
Checked:
- `rules/Segments.fsm`: Transitions entering a join must come from a state.

### Transition::fork_segment_state (14.5.11.8)
A fork segment must always target a State.
Checked:
- `rules/Segments.fsm`: Transitions leaving a fork must target a state.

### Transition::state_is_local (14.5.11.8)
A Transition with kind local must have a composite State or an entry point as its source.
Checked:
- `rules/Transitions.fsm`: A local transition must go from a composite state to a vertex it contains.

### Transition::initial_transition (14.5.11.8)
An initial Transition at the topmost level Region of a StateMachine has no Trigger.
Format: `initial` has no `trigger` field.
- `shape/Unknown.fsm`: Unknown field 'trigger' in 'initial'.

### Transition::fork_segment_guards (14.5.11.8)
A fork segment must not have Guards or Triggers.
Checked:
- `rules/Pseudostates.fsm`: Transitions leaving a fork cannot have guards or triggers.

### Transition::transition_vertices (14.5.11.8)
The source and target Vertices of a Transition must be contained in the same StateMachine as the Transition.
Checked: a target names an element of the same file; a submachine's points are reached through connection point
references.
- `rules/References.fsm`: Transition target 'Nowhere' does not exist.

## Rules of the text (14.2, 14.4)

### A composite state has at least one region (14.2.3.4.1)
A composite State contains at least one Region.
Format: `regions` holds one region or more.
- `shape/Regions.fsm`: Field 'regions' needs one region or more.

### A history pseudostate only in a composite state (14.2.3.7)
A deepHistory (shallowHistory) Pseudostate can only be defined for composite States.
Checked:
- `rules/Pseudostates.fsm`: A history pseudostate can only be inside a composite state.

### The default history transition stays in its region (14.2.3.4.4)
The default history Transition terminates on a specific Vertex of the Region containing the history Pseudostate.
Checked: on every branch, through junctions and choices.
- `rules/HistoryDefault.fsm`: The default transition of a history pseudostate must end inside its region.
- `rules/InitialLeaves.fsm`: The default transition of a history pseudostate must end inside its region.

### The initial transition stays in its region (14.2.3.7)
An initial Pseudostate represents a starting point for a Region; that is, it is the point from which execution of its
contained behavior commences when the Region is entered via default activation.
Checked: on every branch, through junctions and choices; leaving its region, the transition would start the region
again and again.
- `rules/InitialLeaves.fsm`: The transition leaving an initial pseudostate must end inside its region.

### At most one else branch (14.2.3.7)
It is possible to associate a predefined guard denoted as "else" with at most one outgoing Transition.
Checked:
- `rules/Pseudostates.fsm`: A junction can have at most one [else] branch.

### A choice with no true guard is ill formed (14.2.3.7, 14.2.3.8.4)
If none of the guards evaluates to true, then the model is considered ill formed.
Checked: a choice needs an `[else]` branch.
- `rules/Choices.fsm`: A choice needs an [else] branch, taken when no other guard holds.

### A junction where the transition can't stay put has a branch to take (14.2.3.7, 14.2.3.9.2)
If none of the guards evaluates to true … the entire compound transition is disabled. A Transition is enabled if … at
least one full path from the source state configuration to either the target state configuration or to a dynamic choice
Pseudostate in which all guard conditions are true.
Checked: where no source state is left to stay in (after a choice or an exit reference, or after an initial pseudostate,
a history pseudostate's default, one of the machine's entry points or a join), a junction needs an `[else]` branch,
however many pseudostates are on the way (a state's entry point, for instance).
- `rules/AfterChoice.fsm`: A junction reached after a choice needs an [else] branch, taken when no other guard holds.
- `rules/AfterStart.fsm`: A junction reached after an initial pseudostate needs an [else] branch, taken when no other guard holds.
- `rules/AfterStart.fsm`: A junction reached after a history pseudostate needs an [else] branch, taken when no other guard holds.
- `rules/AfterStart.fsm`: A junction reached after an entry point of the machine needs an [else] branch, taken when no other guard holds.
- `rules/AfterStart.fsm`: A junction reached after a join needs an [else] branch, taken when no other guard holds.

### The guards of an entry point's transitions are true (14.2.3.4.7)
Any guards associated with these entry point Transitions must evaluate to true in order for the specification to be
well formed.
Checked: they have no guard.
- `rules/Segments.fsm`: Transitions leaving an entry point cannot have guards.

### An entry point has at most one transition into each region (14.2.3.7)
In each Region of the StateMachine or composite State owning the entryPoint, there is at most a single Transition from
the entry point to a Vertex within that Region.
Checked:
- `rules/Segments.fsm`: Entry point 'in' can have at most one transition into each region.

### An entry point's transitions go inside its state (14.2.3.4.6)
Entry points are origination points for Transitions that terminate on some internal Vertex of the composite State.
Checked: inside, or, as UML's figure of local transitions draws them (14.2.4.9), its state's own border or one of its
exit points, which is then its only transition.
- `rules/Points.fsm`: Transitions leaving entry point 'in' must target a vertex inside 'C'.
- `rules/Points.fsm`: Entry point 'in' leads to an exit point of 'C', which leaves it at once: it can have no other transition.

### An exit point's transitions continue outside its state (14.2.3.4.6)
In a well-formed model, a Transition terminating on an exit point should have a corresponding external Transition
outgoing from the same exit point.
Checked:
- `rules/Entries.fsm`: Exit point 'out' has no outgoing transition: leaving 'L' through it would enter no state.
- `rules/Points.fsm`: Transitions leaving exit point 'out' must target a vertex outside 'C', 'C' itself or one of its entry points.

### An exit point's incoming transitions come from inside its state (14.2.3.4.6, 14.2.3.7)
Transitions originating from a Vertex within the composite State can terminate on the exit point.
Checked: from inside (one of its entry points included) or from the state itself.
- `rules/ExitPoints.fsm`: Transitions entering exit point 'out' must come from inside 'P'.

### A machine's entry point is entered from a submachine state (14.2.3.4.7)
A submachine StateMachine can be entered via its default (initial) Pseudostate or via any of its entry points.
Checked: the machine's own entry point is entered from outside the machine, through a connection point reference of a
submachine state using it, never by a transition inside the machine.
- `rules/Points.fsm`: Entry point 'start' of the state machine cannot have incoming transitions; it is entered from a referencing submachine state's connection point reference.

### A local transition stays inside its composite state (14.2.3.8.1, 14.2.4.9)
For local Transitions the target Vertex must be different from its source Vertex. A local Transition can only exist
within a composite State. Transitions of this kind can only terminate on the border of the composite State, or one of
its exit points, or on a Vertex within the composite State.
Checked: a local transition from a state can't end on one of the state's own entry points. It may end on the state
itself, its border, as UML's figure of local transitions draws it (14.2.4.9), though 14.2.3.8.1 says its target differs
from its source.
- `rules/Transitions.fsm`: A local transition must go from a composite state to a vertex it contains.

### No transition between orthogonal regions (14.2.3.9.6)
A Transition from one Region to another in the same immediate enclosing composite State is not allowed.
Checked:
- `rules/Conflicts.fsm`: A transition cannot go from one orthogonal region of 'O' to another.
- `rules/Crossing.fsm`: A transition cannot go from one orthogonal region of the state machine to another.

### A compound transition is acyclic (14.2.3.8.4)
A trace of this traversal, known as a compound transition, can be represented by an acyclical directed graph.
Checked:
- `rules/Cycles.fsm`: Junctions and choices form a cycle without a state: 'j1*' -> 'c1*' -> 'j1*'.

### A submachine doesn't contain itself (14.2.3.4.7)
A submachine State implies a macro-like insertion of the specification of the corresponding submachine StateMachine.
Checked: a machine that uses itself, directly or through other machines, would be inserted into itself without end.
- `submachines/Self.fsm`: Submachine state 'Again' uses 'Self.fsm', which uses this machine again (directly or through other machines): a machine can't contain itself.
- `submachines/Ping.fsm`: Submachine state 'UsesPong' uses 'Pong.fsm', which uses this machine again (directly or through other machines): a machine can't contain itself.

### Default entry without an initial pseudostate (14.2.3.2, 14.2.3.4.5)
If no initial Pseudostate is defined, there is no single approach defined. One alternative is to treat such a model as
ill formed.
Checked: a region that can be entered by default needs an initial pseudostate.
- `rules/DefaultEntry.fsm`: 'Comp' is entered by default but its region has no initial pseudostate.
- `rules/Reachability.fsm`: The top-level region has no initial pseudostate.
