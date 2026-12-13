# UML semantics

What UML 2.5.1 (chapter 14) says a state machine does when it runs, rule by rule, with the behaviour scripts that
check it in the generated code: `tests/behaviour.rs` runs each script on the C++ of `sml.jinja` and on the TypeScript
of `ts.jinja`, which must print the same lines, those of `tests/behaviour/expected`. What makes a machine valid (the
constraints of 14.5 and the rules of the text) is `tests/uml-constraints.md`, checked against the test cases.

Each `###` heading is a rule, with its section of the specification. Under it, a line per script that checks it,
`` - `<script>` ``, or `- not applicable: <reason>`. `tests/behaviour.rs::uml_semantics` fails when a rule names no
script or one that doesn't exist, or when a point of `docs/UML-CONFORMANCE.md`'s "Not defined by UML" isn't a rule of
"Where UML leaves the semantics undefined". A rule of the specification that isn't here is a hole: add it, with its
scripts.

## Run-to-completion and events

### Starting runs the initial compound transition (14.2.3.9.1)
- `tests/behaviour/scripts/examples/MediaPlayer-hierarchy-orthogonal-regions-choice.script`

### One event at a time, each step ending in a stable configuration (14.2.3.9.1)
- `tests/behaviour/scripts/semantics/Queue-order-events-first-first.script`

### An event that enables no transition and is not deferred is discarded (14.2.3.9.1)
- `tests/behaviour/scripts/semantics/Discard-event-no-transition-takes.script`

### Each bottom-level region fires at most one transition per event (14.2.3.9.1)
- `tests/behaviour/scripts/semantics/Priority-inner-transitions-take-orthogonal.script`

### Several triggers on a transition are disjunctive (14.2.3.8)
- `tests/behaviour/scripts/semantics/Triggers-several-triggers.script`
- `tests/behaviour/scripts/semantics/Composite-completion-state-initial-effects.script`

### An any-receive trigger takes the events no other transition of its source names (14.2.3.9.2)
- `tests/behaviour/scripts/semantics/Any-all-takes-events-state.script`

### Guards are evaluated before the compound transition fires (14.2.3.8.3, 14.2.3.9.2)
- `tests/behaviour/scripts/semantics/GuardsFirst-one-event-several-regions.script`

### A transition is enabled only when a whole path has true guards (14.2.3.9.2)
- `tests/behaviour/scripts/semantics/Junctions-static-transition-only-fires.script`

### A state test holds while its state is active (14.2.3.8.3)
- `tests/behaviour/scripts/semantics/Tests-state-test-s-holds.script`

## Priorities and conflicts

### A substate's transition has priority over its enclosing state's (14.2.3.9.4)
- `tests/behaviour/scripts/semantics/Priority-inner-transitions-take-orthogonal.script`

### An internal transition conflicts only with transitions leaving its state (14.2.3.9.3)
- `tests/behaviour/scripts/semantics/InternalPriority-substate-s-internal-transition.script`

## Entering and exiting states

### The execution sequence: exits to the least common ancestor, the effect, then entries (14.2.3.9.6, Figure 14.2)
- `tests/behaviour/scripts/semantics/Figure-14-2-exits-up.script`

### Entry behaviors after the incoming effect, from the outermost state (14.2.3.4.5, 14.2.3.8.4)
- `tests/behaviour/scripts/semantics/Figure-14-2-exits-up.script`
- `tests/behaviour/scripts/semantics/Nested-transitions-into-out-states.script`

### Exit behaviors from the innermost state, the state's own last (14.2.3.4.6, 14.2.3.8.2)
- `tests/behaviour/scripts/semantics/Group-transition-leaving-composite-state.script`

### The machine is in a state from before its entry behavior until after its exit behavior (14.2.3.4.5, 14.2.3.4.6)
- `tests/behaviour/scripts/semantics/InState-machine-state-from-before.script`

### A do activity starts after the entry behavior, and is aborted before the exit behavior (14.2.3.4.3, 14.2.3.4.6)
- `tests/behaviour/scripts/semantics/DoOrder-activity-starts-after-entry.script`

### An internal transition doesn't affect the do activity (14.2.3.4.3)
- `tests/behaviour/scripts/semantics/DoInternal-internal-transition-stop-activity.script`

### Default entry of a region through its initial pseudostate (14.2.3.2, 14.2.3.4.5)
- `tests/behaviour/scripts/semantics/Forks-fork-orthogonal-regions-join.script`

### Explicit entry of one region enters the other orthogonal regions by default (14.2.3.2, 14.2.3.4.5)
- `tests/behaviour/scripts/semantics/Explicit-transition-into-one-region.script`

### Leaving an orthogonal state exits each region, then the state (14.2.3.4.6)
- `tests/behaviour/scripts/semantics/RegionOrder-orthogonal-regions-entered-left.script`

## Transitions

### External transitions exit their source; internal ones don't (14.2.3.8.1)
- `tests/behaviour/scripts/semantics/Self-transitions-leave-re-enter.script`

### Local transitions don't exit their composite state (14.2.3.8.1, 14.2.3.8.2)
- `tests/behaviour/scripts/semantics/Local-transitions-leave-composite-state.script`

## Completion

### A simple state completes after its entry and do activities (14.2.3.8.3)
- `tests/behaviour/scripts/semantics/Work-activities-state-completes-end.script`

### A composite state completes when every region reached its final state and its do activities ended (14.2.3.6, 14.2.3.8.3)
- `tests/behaviour/scripts/semantics/AllFinal-orthogonal-state-completes-every.script`
- `tests/behaviour/scripts/semantics/Waits-composite-or-submachine-state.script`

### A submachine state completes when its submachine reached its final state and its do activities ended (14.2.3.8.3)
- `tests/behaviour/scripts/semantics/Waits-composite-or-submachine-state.script`
- `tests/behaviour/scripts/examples/Order-payment-submachine-entry-exit.script`
- `tests/behaviour/scripts/semantics/Boss-submachine-s-activity-ended.script`
- `tests/behaviour/scripts/semantics/Chief-submachine-s-activity-ended.script`

### Completion events go before the waiting events (14.2.3.8.3)
- `tests/behaviour/scripts/semantics/Deferred-events-arrival-order-after.script`
- `tests/behaviour/scripts/semantics/DeferCompletion-completion-events-go-before.script`

### A completion transition with a false guard is not taken (14.2.3.8.3)
- `tests/behaviour/scripts/semantics/GuardedCompletion-completion-transition-false-guard.script`

### Completing every top-level region finishes the machine (14.2.3.8.3)
- `tests/behaviour/scripts/examples/MediaPlayer-hierarchy-orthogonal-regions-choice.script`
- `tests/behaviour/scripts/semantics/Keywords-c-as-names-lost.script`

## Deferred events

### A deferred event waits until a state no longer defers it (14.2.3.4.4)
- `tests/behaviour/scripts/semantics/Defer-deferred-events-replayed-after.script`

### A transition of the deferring state that names the event takes it (14.2.3.4.4)
- `tests/behaviour/scripts/semantics/Override-deferred-event-taken-transition.script`

### An event deferred by a composite state stays deferred while it is active (14.2.3.4.4)
- `tests/behaviour/scripts/semantics/DeferComposite-event-deferred-composite-state.script`

## History

### Shallow history restores the last direct substate (14.2.3.4.4)
- `tests/behaviour/scripts/semantics/ShallowHistory-shallow-history-restores-one.script`
- `tests/behaviour/scripts/semantics/DeepHistory-deep-history-restores-every.script`

### Deep history restores the whole last configuration (14.2.3.4.4)
- `tests/behaviour/scripts/semantics/ShallowHistory-shallow-history-restores-one.script`
- `tests/behaviour/scripts/semantics/DeepHistory-deep-history-restores-every.script`
- `tests/behaviour/scripts/semantics/Host-deep-history-resumes-submachine.script`

### The default history transition on the first entry and after the final state (14.2.3.4.4, 14.2.3.4.5)
- `tests/behaviour/scripts/semantics/HistoryDefault-history-default-transition-first.script`

### Without a default history transition, the region's default entry (14.2.3.4.4)
- `tests/behaviour/scripts/semantics/HistoryNone-history-without-default-transition.script`

## Pseudostates

### A fork enters orthogonal regions; a join waits for all its sources (14.2.3.7)
- `tests/behaviour/scripts/semantics/Forks-fork-orthogonal-regions-join.script`

### A junction's guards are evaluated before the compound transition (14.2.3.7)
- `tests/behaviour/scripts/semantics/DynamicChoice-choice-evaluates-guards-after.script`
- `tests/behaviour/scripts/semantics/DynamicJunction-junction-evaluates-guards-before.script`

### A junction with no true guard and no else disables the transition (14.2.3.7)
- `tests/behaviour/scripts/semantics/NoElse-junction-whose-guards-all.script`

### A choice's guards are evaluated when it is reached, after the effects before it (14.2.3.7)
- `tests/behaviour/scripts/semantics/DynamicChoice-choice-evaluates-guards-after.script`
- `tests/behaviour/scripts/semantics/DynamicJunction-junction-evaluates-guards-before.script`

### Else is taken when no other guard holds (14.2.3.7)
- `tests/behaviour/scripts/semantics/ChoiceGuards-several-true-guards-choice.script`
- `tests/behaviour/scripts/semantics/LeaveHost-exit-reference-s-branches.script`

### Entering through an entry point: the state's entry, then the point's transition (14.2.3.4.6, 14.2.3.7)
- `tests/behaviour/scripts/semantics/Points-entry-exit-composite-state.script`
- `tests/behaviour/scripts/semantics/Composite-entry-point-leading-two.script`

### An entry point without a transition inside enters its state by default (14.2.3.4.6)
- `tests/behaviour/scripts/semantics/EntryDefault-entry-point-without-transition.script`

### An entry point with transitions into several regions acts as a fork (14.2.3.7)
- `tests/behaviour/scripts/semantics/EntryFork-entry-point-several-transitions.script`

### Leaving through an exit point: the inner effect, the state's exit, then the outer effect (14.2.3.4.6, 14.2.3.7)
- `tests/behaviour/scripts/semantics/Points-entry-exit-composite-state.script`
- `tests/behaviour/scripts/semantics/Hops-effects-between-exits-several.script`

### An exit point can lead back into its own state, or to one of its entry points (14.2.4.9)
- `tests/behaviour/scripts/semantics/Loopback-exit-point-or-exit.script`

### Terminate stops the machine, aborting the do activities (14.2.3.7)
- `tests/behaviour/scripts/semantics/Term-terminate-source-left-machine.script`
- `tests/behaviour/scripts/semantics/TermAbort-terminate-activities-states-still.script`
- `tests/behaviour/scripts/semantics/OrthoTerm-terminate-region-other-regions.script`

### A terminate inside a submachine terminates the whole machine (14.2.3.4.7, 14.2.3.7)
- `tests/behaviour/scripts/semantics/Halts-terminate-inside-submachine-terminates.script`

## Submachines

### A submachine is entered by default, or through its entry points (14.2.3.4.7, 14.2.3.5)
- `tests/behaviour/scripts/examples/Order-payment-submachine-entry-exit.script`
- `tests/behaviour/scripts/semantics/EntryMachine-machine-s-entry-exit.script`

### A submachine is left through its final state, a group transition or its exit points (14.2.3.4.7, 14.2.3.5)
- `tests/behaviour/scripts/examples/Order-payment-submachine-entry-exit.script`
- `tests/behaviour/scripts/semantics/LeaveHost-exit-reference-s-branches.script`

### An exit reference can lead back into its own submachine state (14.2.4.9)
- `tests/behaviour/scripts/semantics/Loopback-exit-point-or-exit.script`

### Each submachine state is an instance of its own (14.2.3.4.7)
- `tests/behaviour/scripts/semantics/Twins-two-submachine-states-using.script`

## Protocol state machines

### Preconditions, postconditions and state invariants are checked (14.4.3.2)
- `tests/behaviour/scripts/semantics/Door-protocol-machines-check-preconditions.script`

### A branch is selected by its precondition (14.4.3.2)
- `tests/behaviour/scripts/semantics/Valve-protocol-machines-select-branch.script`

### An event no transition refers to is allowed in every state (14.4.3.2.3)
- `tests/behaviour/scripts/semantics/Pinged-protocol-machines-event-no.script`

## Where fsm differs from UML

The run-time rules `docs/UML-CONFORMANCE.md` (fsm-cli's) describes under "Differences".

### Exit points reached from several orthogonal regions (14.2.3.7)
- `tests/behaviour/scripts/semantics/Both-exit-point-reached-from.script`

### Transitions of orthogonal regions leaving their state (14.2.3.9.3, 14.2.3.9.5)
- `tests/behaviour/scripts/semantics/Clash-one-event-orthogonal-regions.script`
- `tests/behaviour/scripts/semantics/NestedLeave-one-event-orthogonal-regions.script`
- `tests/behaviour/scripts/semantics/Regions-one-event-orthogonal-two.script`

## Where UML leaves the semantics undefined

The choices `docs/UML-CONFORMANCE.md` describes under "Not defined by UML": each of its points is a rule here
(`tests/behaviour.rs::uml_semantics` checks it).

### Default entry without an initial pseudostate (14.2.3.2, 14.2.3.4.5)
- not applicable: an error of the validator, which the generated code never meets

### Several true guards on a choice or junction (14.2.3.7)
- `tests/behaviour/scripts/semantics/ChoiceGuards-several-true-guards-choice.script`
- `tests/behaviour/scripts/semantics/JunctionGuards-several-true-guards-junction.script`

### Local transitions of a state with several regions (14.2.3.8.2)
- `tests/behaviour/scripts/semantics/Restart-local-transition-from-state.script`
- `tests/behaviour/scripts/semantics/Underneath-substate-s-transition-keeps.script`
- `tests/behaviour/scripts/semantics/Sharer-transition-leaving-state-several.script`

### Conflicting transitions (14.2.3.9.3, 14.2.3.9.4)
- `tests/behaviour/scripts/semantics/Conflict-conflicting-transitions-state-first.script`

### One event in several orthogonal regions (14.2.3.9.1)
- `tests/behaviour/scripts/semantics/Ordered-one-event-orthogonal-regions.script`
- `tests/behaviour/scripts/semantics/Picker-one-event-orthogonal-regions.script`

### Simultaneous completion events (14.2.3.8.3)
- `tests/behaviour/scripts/semantics/Completions-simultaneous-completion-events-order.script`

### Order of events (14.2.3.9.1, 14.2.3.8)
- `tests/behaviour/scripts/semantics/Queue-order-events-first-first.script`
- `tests/behaviour/scripts/semantics/Deferred-events-arrival-order-after.script`

### Deferred events and enclosing states (14.2.3.4.4, 14.5.9.6)
- `tests/behaviour/scripts/semantics/Enclosing-state-deferring-event-has.script`

### Deferred events and orthogonal regions (14.2.3.4.4, 14.5.9.6)
- `tests/behaviour/scripts/semantics/Shared-event-one-region-defers.script`

### Internal transitions and transitions of substates (14.2.3.9.3, 14.2.3.9.4)
- `tests/behaviour/scripts/semantics/Inner-internal-transition-state-transition.script`

### Entering and leaving orthogonal regions (14.2.3.4.5, 14.2.3.4.6)
- `tests/behaviour/scripts/semantics/RegionOrder-orthogonal-regions-entered-left.script`
- `tests/behaviour/scripts/semantics/EntryFork-entry-point-several-transitions.script`

### Local transitions to their own state's border (14.2.3.8.1, 14.2.4.9)
- `tests/behaviour/scripts/semantics/LocalSelf1-state-s-local-transition.script`
- `tests/behaviour/scripts/semantics/OwnBorder-entry-point-s-transition.script`
- `tests/behaviour/scripts/semantics/OwnBorder-entry-point-s-transition2.script`

### Fork branches (14.2.3.8.4)
- `tests/behaviour/scripts/semantics/Fork-branches-effects-file-order.script`

### Joins (14.2.3.7, 14.2.3.8.4)
- `tests/behaviour/scripts/semantics/Forks-fork-orthogonal-regions-join.script`

### A state machine run by itself (14.2.3.5)
- `tests/behaviour/scripts/semantics/Alone-machine-run-itself-starts.script`

### Protocol state machine interpretation (14.4.3.1)
- `tests/behaviour/scripts/semantics/Door-protocol-machines-check-preconditions.script`

### Submachines of the other kind (14.4.3.1)
- `tests/behaviour/scripts/semantics/Mixed-protocol-machine-behavioral-submachine.script`

### Unexpected events in a protocol state machine (14.4.3.2.1)
- `tests/behaviour/scripts/semantics/Door-protocol-machines-check-preconditions.script`
- `tests/behaviour/scripts/semantics/Pinged-protocol-machines-event-no.script`

### False postconditions and state invariants (14.4.3.2.2, 14.5.9.6)
- `tests/behaviour/scripts/semantics/Lamp-protocol-machines-after-false.script`

### Other triggers in a protocol state machine (14.4.3.2.4)
- `tests/behaviour/scripts/semantics/Session-protocol-machines-deferred-events.script`
- `tests/behaviour/scripts/semantics/Selects-protocol-machines-completion-or.script`
