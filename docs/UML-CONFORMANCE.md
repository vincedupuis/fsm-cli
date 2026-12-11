# UML Conformance

`fsm`'s state machines (the `.fsm` file format, `fsm check`, `fsm export` and the code the bundled templates generate) and those of UML 2.5.1 (OMG formal/17-12-05, chapter 14 "StateMachines"). Numbers in parentheses are the specification's sections.

- [Supported features](#supported-features)
- [Differences](#differences)
- [Not defined by UML](#not-defined-by-uml)
- [Not supported](#not-supported)

## Supported features

- Simple, composite and orthogonal states (14.2.3.4.1)
- State machines with several top-level regions (14.2.3.2)
- Submachine states and connection point references (14.2.3.4.7, 14.2.3.5)
- Entry and exit points, of composite states and of the state machine (14.2.3.7, 14.5.9.8)
- Final states (14.2.3.6)
- Initial pseudostates (14.2.3.7)
- Shallow history pseudostates, in composite states (14.2.3.4.4, 14.2.3.7)
- Deep history pseudostates, in composite states (14.2.3.4.4, 14.2.3.7)
- Choice pseudostates (14.2.3.7)
- Junction pseudostates (14.2.3.7)
- Fork pseudostates (14.2.3.7)
- Join pseudostates (14.2.3.7)
- Terminate pseudostates (14.2.3.7)
- Entry, exit and doActivity behaviors (14.2.3.4.3)
- Deferrable events (14.2.3.4.4, 14.2.4.8.6)
- State invariants, on any state; in a protocol state machine, shown in square brackets under the name (14.5.9.6, 14.4.4.1)
- Stereotypes on states (12.3.3.4)
- External, local and internal transitions (14.2.3.8.1)
- Transitions with several triggers, a guard (conditions combined with `!`, `&&`, `||`) and an effect (action) (14.2.3.8)
- State tests in guards (`in(S)`) (14.2.3.8.3)
- `else` on the branches of a choice, junction, exit point or exit reference (14.2.3.7)
- Completion transitions (14.2.3.8.3)
- Relative time events (13.3.3.4)
- Any-receive events (`all`) (13.3.3.2)
- Protocol state machines, with preconditions and postconditions, and without history pseudostates, entry, exit and do behaviors, or transition actions (14.4, 14.5.4.5, 14.5.5.6)
- Comments attached to any element (7.2.3.2)
- The context of a state machine, by its name (14.2.3.1)

## Differences

Some of these restrict what UML allows, so that a valid machine never gets stuck, fails or depends on an arbitrary choice when it runs.

Each difference links to an example: a picture, drawn by `fsm export`, and its machine in [`conformance/`](conformance/). In them, green is valid here, as in UML; red is what UML allows but is an error here, which `fsm check` reports (a red note says it when the file can't hold it at all); blue notes give the rule here.

### Behaviors (13.2)

UML allows any `Behavior`, in any language. Here a behavior is argument-less calls separated by `;`, without variables or expressions.

Example: [Behaviors.png](conformance/Behaviors.png) (machine: [Behaviors.fsm](conformance/Behaviors.fsm))

### Guards and constraints (7.6, 14.2.3.8)

UML allows any Boolean `ValueSpecification`. Here they are argument-less calls combined with `!`, `&&`, `||` and parentheses. As in UML, the calls must have no side effects (14.5.11.6): they may be evaluated without their transition firing.

Example: [Guards.png](conformance/Guards.png) (machine: [Guards.fsm](conformance/Guards.fsm))

### State tests (14.2.3.8.3)

UML lets a guard test the states of the current machine, or of another reachable object, by name or by a qualified path. Here `in(S)` tests a state of the same machine, by its name, unique in the machine: a submachine state, but not the states of its submachine.

Example: [StateTests.png](conformance/StateTests.png) (machine: [StateTests.fsm](conformance/StateTests.fsm))

### Signal and call events (13.3.3.2)

UML distinguishes them. Here both are event names. An event matches only a trigger with its own name: there are no signal types to specialize.

Example: [Events.png](conformance/Events.png) (machine: [Events.fsm](conformance/Events.fsm))

### Time events (13.3.3.4)

UML allows any time expression. Here a relative time event is `after(<number><ms|s|m|h>)`, only on transitions leaving a state.

Example: [TimeEvents.png](conformance/TimeEvents.png) (machine: [TimeEvents.fsm](conformance/TimeEvents.fsm))

### Deferrable events (14.2.3.4.4)

UML allows any event to be deferred. Here only named events can be, not time events or `all`.

Example: [DeferredEvents.png](conformance/DeferredEvents.png) (machine: [DeferredEvents.fsm](conformance/DeferredEvents.fsm))

### Stereotypes (12.3.3.4)

UML defines stereotypes in profiles, for any metaclass the profile references, with properties (traditionally, tagged values). Here a state can have one stereotype, which is only a name.

Example: [Stereotypes.png](conformance/Stereotypes.png) (machine: [Stereotypes.fsm](conformance/Stereotypes.fsm))

### Names (7.4.3.2)

UML's names are optional, and the members of a namespace must be distinguishable: by their names, or by their metaclasses when they share a name. Here:

- states and pseudostates have a name, except initial and history pseudostates, which have none;
- the regions of a state with several regions have a name; a single region may have one or not;
- transitions have no name.

Names are unique in the whole machine, except entry and exit points, whose names are unique on their state (or on the machine). Names can't contain spaces or dots; a point can't be named `initial`, `history` or `deepHistory`. An element left unnamed gets a generated name, ending with `*` (`choice1*`); a name contains `*` nowhere else.

Example: [Names.png](conformance/Names.png) (machine: [Names.fsm](conformance/Names.fsm))

### Initial and history pseudostates (14.2.3.7, 14.2.4.6)

UML allows them to be named, and, in a classifier behavior, the initial transition to be labeled with the event that creates the object. Here they have no name, the initial transition isn't labeled with an event, a history's default transition has no guard, and a transition can't target an initial pseudostate. UML allows an initial pseudostate without a transition; here it needs exactly one: without it, the region would have no state to start in, and with a guard that is false, a history would have none to restore into.

Example: [InitialHistory.png](conformance/InitialHistory.png) (machine: [InitialHistory.fsm](conformance/InitialHistory.fsm))

### Choices and junctions (14.2.3.7, 14.2.3.8.3)

UML treats a branch without a guard as always true, and makes a choice ill formed when no guard is true, only recommending an `else` branch. Here a branch without a guard is an error when there are other branches. Branches tested where the transition can't stay put need an `[else]`, unless one has no guard: after a choice and after an exit reference (the source state was left), and after an initial pseudostate, a history pseudostate's default transition, one of the machine's entry points and a join (there is no source state to stay in). Elsewhere, when no guard is true, the transition doesn't fire, as in UML. In a protocol state machine, preconditions take the place of guards. Without these rules, the machine could stop in the middle of a transition, with no branch to take, or take a branch without a guard where another was meant.

Example: [ChoicesJunctions.png](conformance/ChoicesJunctions.png) (machine: [ChoicesJunctions.fsm](conformance/ChoicesJunctions.fsm))

### Completion transitions (14.2.3.8.3)

UML allows completion transitions to form a cycle: a state that completes at once, entered again through its own completion transitions, completes again. Here such a cycle is an error, guarded or not: the machine would go around it forever, without waiting for an event.

Example: [Completions.png](conformance/Completions.png) (machine: [Completions.fsm](conformance/Completions.fsm))

### Submachines using themselves (14.2.3.4.7)

UML inserts a submachine into the state that uses it, like a macro, and doesn't say what happens when a machine uses itself, directly or through other machines: the insertion would never end. Here that is an error.

Example: [Folder.png](conformance/Folder.png) (machine: [Folder.fsm](conformance/Folder.fsm))

### Transitions leaving an entry point (14.2.3.4.7, 14.2.3.7)

UML lets them have guards, which must evaluate to true for the model to be well formed. Here they are all taken, as a fork's are: they have no guard (no precondition, in a protocol state machine). A false guard would leave a region of the state entered with no state active in it.

Example: [EntryPoints.png](conformance/EntryPoints.png) (machine: [EntryPoints.fsm](conformance/EntryPoints.fsm))

### Unreachable elements (14.2.3.4.5, 14.2.3.5)

UML allows a state that can never be entered, an entry point of the machine without an outgoing transition, and an exit reference without an outgoing transition. Here they are errors: entered through such an entry point, or left through such an exit reference, the machine would have nowhere to go.

Example: [Unreachable.png](conformance/Unreachable.png) (machine: [Unreachable.fsm](conformance/Unreachable.fsm))

### Exit references (14.2.3.4.7, 14.2.3.5)

UML says that a submachine leaving through one of its exit points leaves its submachine state through the matching exit reference, but doesn't require the submachine state to have one. Here a submachine state needs an exit reference for each exit point of its submachine: without one, the submachine leaving through that point would leave the submachine state active with nothing running in it.

Example: [ExitReferences.png](conformance/ExitReferences.png) (machine: [ExitReferences.fsm](conformance/ExitReferences.fsm))

### Exit points reached from several orthogonal regions (14.2.3.7)

UML makes an exit point reached from several orthogonal regions act as a join: the state is left once each of these regions has reached it. Here the first region to reach it leaves the state, and the other regions are left with it, as when a transition of one region leaves the state. The transitions reaching it can have triggers and guards.

Example: [ExitPointRegions.png](conformance/ExitPointRegions.png) (machine: [ExitPointRegions.fsm](conformance/ExitPointRegions.fsm))

### Transitions of orthogonal regions leaving their state (14.2.3.9.3, 14.2.3.9.5)

UML says that two transitions conflict when they exit a same state, and that only one of them fires: so do, on one event, a transition leaving the state that holds the regions and one staying inside its own region, as leaving the state exits the other's source too. Here both fire: the transitions staying inside first, in region order, then the one leaving the state, which leaves what they entered; nested, those leaving less fire first. Two leaving the same state on one event, without guards and to different targets or with different actions, are an error: only the first in region order would fire, and the other never.

Example: [RegionsLeaving.png](conformance/RegionsLeaving.png) (machine: [RegionsLeaving.fsm](conformance/RegionsLeaving.fsm))

### Context (14.2.3.1)

UML's context is a classifier of the model, whose operations and receptions define the machine's triggers, or none, for a stand-alone machine. Here it is only a name: there are no classes or operations behind it, and triggers are event names. A protocol state machine needs one.

Example: [DoorProtocol.png](conformance/DoorProtocol.png) (machine: [DoorProtocol.fsm](conformance/DoorProtocol.fsm))

### Top state (14.2.3.1, 14.2.3.2, 14.2.4.4.2)

UML's state machine isn't a state: it holds regions, and is drawn as a frame, or without one, with its entry and exit points on the frame or within the state graph. Here a state machine is also a state, its top state: a composite state named as the machine, which holds everything else, with the machine's entry and exit points on its border. It can have what a composite state can: behaviors, deferred events, an invariant, internal transitions, transitions to itself, to its entry points and to what it holds, and histories in its regions. It means what a UML machine holding this composite state alone means: the machine starts by entering it, and finishes, leaving it, when it completes and none of its own completion transitions is taken. Nothing is around it, so its transitions don't leave the machine but through its exit points.

Example: [TopState.png](conformance/TopState.png) (machine: [TopState.fsm](conformance/TopState.fsm))

## Not defined by UML

Each point links to an example, as above. In them, green is what happens here; gray is what UML would also allow but doesn't happen here; red is an error here, which `fsm check` reports; blue notes give the rule here.

### Default entry without an initial pseudostate (14.2.3.2, 14.2.3.4.5)

UML leaves undefined what happens when a region is entered by default and has no initial pseudostate: the model may be ill formed, or the composite state treated as a simple state. Here it is an error wherever a region can be entered by default: its state targeted on its border, another region of its state entered explicitly, a fork or an entry point that doesn't reach it, a history with nothing to restore and no default transition, and the machine's top state when it starts. The region would have no state to start in.

Example: [DefaultEntry.png](conformance/DefaultEntry.png) (machine: [DefaultEntry.fsm](conformance/DefaultEntry.fsm))

### Several true guards on a choice or junction (14.2.3.7)

UML leaves undefined which branch is taken when several guards are true. Here the first true branch in file order is taken; `else` is taken last.

Example: [SeveralGuards.png](conformance/SeveralGuards.png) (machine: [SeveralGuards.fsm](conformance/SeveralGuards.fsm))

### Conflicting transitions (14.2.3.9.3, 14.2.3.9.4)

UML leaves undefined which of two conflicting transitions of the same state fires when both are enabled. Here, when several transitions of a state are enabled, the first in file order fires. Two transitions leaving the same state with the same trigger and no guard are an error, and so are several completion transitions without guards: the second would never fire.

Example: [Conflicts.png](conformance/Conflicts.png) (machine: [Conflicts.fsm](conformance/Conflicts.fsm))

### One event in several orthogonal regions (14.2.3.9.1)

UML leaves undefined the order of the transitions an event fires in orthogonal regions. Here they fire in the order of their regions: top to bottom, or left to right, a submachine's transitions at its submachine state's place, except that a transition leaving the state that holds the regions fires after those staying inside (see [Transitions of orthogonal regions leaving their state](#transitions-of-orthogonal-regions-leaving-their-state-142393-142395)). Their guards are all evaluated before any of them fires, a submachine's included.

Example: [RegionsEvent.png](conformance/RegionsEvent.png) (machine: [RegionsEvent.fsm](conformance/RegionsEvent.fsm))

### Simultaneous completion events (14.2.3.8.3)

UML leaves undefined the order of completion events that occur together in orthogonal regions. Here they are processed in the order their states completed, all before the next event.

Example: [SimultaneousCompletions.png](conformance/SimultaneousCompletions.png) (machine: [SimultaneousCompletions.fsm](conformance/SimultaneousCompletions.fsm))

### Order of events (14.2.3.9.1, 14.2.3.8)

UML leaves undefined the order of dispatching events, and the duration of a transition. Here events are processed first in, first out: an event sent from an action goes after the events already waiting, and deferred events, in the order they arrived, are dispatched again as soon as the machine is in a configuration that no longer defers them, after the completion events and before the other waiting events. A transition takes the time its actions take; events and timers that occur meanwhile wait in the queue.

Example: [EventOrder.png](conformance/EventOrder.png) (machine: [EventOrder.fsm](conformance/EventOrder.fsm))

### Deferred events and enclosing states (14.2.3.4.4, 14.5.9.6)

UML gives two readings when a state defers an event that a transition of an enclosing state takes. Here the deferring state has priority, as a substate does: the event is deferred.

Example: [DeferEnclosing.png](conformance/DeferEnclosing.png) (machine: [DeferEnclosing.fsm](conformance/DeferEnclosing.fsm))

### Deferred events and orthogonal regions (14.2.3.4.4, 14.5.9.6)

UML doesn't say what becomes of an event that one region defers while another region takes it. Here the region that takes it consumes it: it isn't kept for the region that deferred it.

Example: [DeferRegions.png](conformance/DeferRegions.png) (machine: [DeferRegions.fsm](conformance/DeferRegions.fsm))

### Internal transitions and transitions of substates (14.2.3.9.3, 14.2.3.9.4)

UML says that an internal transition conflicts only with the transitions that leave its state, and that only transitions in mutually orthogonal regions fire together. Here, when a state's internal transition and a transition of one of its substates take the same event, only the substate's fires, as a substate's transition has priority. So it is for a state's local transition into one of its regions and a transition of a substate in another region.

Example: [InternalSubstate.png](conformance/InternalSubstate.png) (machine: [InternalSubstate.fsm](conformance/InternalSubstate.fsm))

### Entering and leaving orthogonal regions (14.2.3.4.5, 14.2.3.4.6)

UML doesn't order the regions of a state when it is entered or left. Here they are entered, and left, in the order of the regions: top to bottom, or left to right. An entry point with several transitions works as a fork.

Example: [RegionOrder.png](conformance/RegionOrder.png) (machine: [RegionOrder.fsm](conformance/RegionOrder.fsm))

### Local transitions of a state with several regions (14.2.3.8.2)

UML says that a local transition runs the exit behaviors of the source's active substates and the entry behaviors of its target, but not those of the state containing them, and doesn't say which regions it leaves when that state has several. Here only the region holding the target is left and entered again; the other regions keep their states.

Example: [LocalRegions.png](conformance/LocalRegions.png) (machine: [LocalRegions.fsm](conformance/LocalRegions.fsm))

### Local transitions to their own state's border (14.2.3.8.1, 14.2.4.9)

UML's figure of local transitions draws one from a composite state's border to its border, inside it, but UML says that a local transition's target differs from its source, and doesn't say what it does; nor what a transition from an entry point to its own state's border, or to one of the state's exit points, does. Here a local transition from a state to itself leaves the state's active substates and enters its regions again by default; the state's own exit and entry behaviors don't run. From one of its entry points, a transition to the state's border enters its regions by default, after its effect; one to one of its exit points leaves the state at once: its entry, the effect, its exit, and it is then the entry point's only transition. They are drawn inside the state, as UML draws them.

Example: [LocalSelf.png](conformance/LocalSelf.png) (machine: [LocalSelf.fsm](conformance/LocalSelf.fsm))

### Fork branches (14.2.3.8.4)

UML executes the effects of a fork's branches, at least conceptually, concurrently. Here they run in the order of the fork's outgoing transitions in the file, then the targets are entered in the order of their regions: top to bottom, or left to right.

Example: [ForkBranches.png](conformance/ForkBranches.png) (machine: [ForkBranches.fsm](conformance/ForkBranches.fsm))

### Joins (14.2.3.7, 14.2.3.8.4)

UML forbids triggers on the transitions entering a join, so they are completion transitions, and leaves undefined what becomes of a source state's completion while the others have not completed. Here it waits: the join fires once all its source states have completed.

Example: [Joins.png](conformance/Joins.png) (machine: [Joins.fsm](conformance/Joins.fsm))

### A state machine run by itself (14.2.3.5)

UML defines a state machine's entry and exit points through the submachine states that use it. Here a machine run by itself can also be started through one of its entry points, and on reaching one of its exit points it leaves its states and reports which point it left through.

Example: [RunAlone.png](conformance/RunAlone.png) (machine: [RunAlone.fsm](conformance/RunAlone.fsm))

### Protocol state machine interpretation (14.4.3.1)

UML allows a declarative reading (a contract for the callers) or an executable one (the machine receives the calls). Here it is executable: the machine receives the events, and one it doesn't allow is reported as a violation.

Example: [ProtocolExecutable.png](conformance/ProtocolExecutable.png) (machine: [ProtocolExecutable.fsm](conformance/ProtocolExecutable.fsm))

### Submachines of the other kind (14.4.3.1)

UML lets protocol state machines use submachines, without saying whether a behavioral state machine can be one, or a protocol state machine the submachine of a behavioral one. Here both are allowed, and each machine keeps the rules of its own kind: a behavioral submachine runs its behaviors and actions, a protocol one reports the events and preconditions it doesn't allow.

Example: [OtherKind.png](conformance/OtherKind.png) (machine: [OtherKind.fsm](conformance/OtherKind.fsm))

### Unexpected events in a protocol state machine (14.4.3.2.1)

UML leaves undefined what happens when an event matches no transition of the current state, or only transitions whose preconditions are false, and calls it a precondition violation. Here it is reported as a precondition violation, except for a deferred event. An event that no transition names is allowed in every state (14.4.3.2.3). With several regions, an event is a violation only when no region takes it.

Example: [UnexpectedEvents.png](conformance/UnexpectedEvents.png) (machine: [UnexpectedEvents.fsm](conformance/UnexpectedEvents.fsm))

### False postconditions and state invariants (14.4.3.2.2, 14.5.9.6)

UML leaves undefined what happens when a postcondition or a state invariant is false. Here invariants are checked after every step, and postconditions after their transition; a false one is reported as a constraint violation, and the machine stays in the state it reached.

Example: [FalseConditions.png](conformance/FalseConditions.png) (machine: [FalseConditions.fsm](conformance/FalseConditions.fsm))

### Other triggers in a protocol state machine (14.4.3.2.4)

UML leaves undefined the meaning of triggers that aren't operation calls. Here time events and completion transitions behave as in a behavioral state machine, and are never a violation.

Example: [ProtocolTriggers.png](conformance/ProtocolTriggers.png) (machine: [ProtocolTriggers.fsm](conformance/ProtocolTriggers.fsm))

## Not supported

- State machine extension: inheritance and redefinition (`«extended»`, `«final»`) (14.3), by design: machines are reused through submachine states and connection point references
- Transition-oriented notation: signal and action symbols along a transition, and `via` connection point references (14.2.4.8.1–14.2.4.8.3, 14.2.4.7), by design: a transition's trigger, guard and action are its label's text
- Send signal actions (16.3.3.2), by design: behaviors are argument-less calls, and the code implementing them sends what it needs
- Change events (`when`) (13.3.3.3): there are no variables or expressions whose change could be watched
- Absolute time events (`at`) (13.3.3.4): the grammar has no time expressions; a time event is a timer started when its state is entered
- Event parameters (13.3.3.2): behaviors and guards are argument-less calls, so nothing could read them
- Ports on triggers (13.3.3.2): the context is only a name, without ports
- State machine parameters, and state machines as methods of operations or receptions (13.2.3.2, 14.2.3.1): behaviors are argument-less calls, and the context is only a name, without operations
- Template state machines (7.3, 14.2.3.1): machines are reused through submachine states, not bound to template parameters
- Operations referred by protocol transitions (14.4.3.2): the context is only a name, without operations to refer to; triggers are event names
- Protocol conformance (`ProtocolConformance`) (14.4.3.3): it declares that a state machine, protocol or behavioral, follows a general protocol state machine, a kind of extension
- Name tab (14.2.4.4): a state's name is in its name compartment
- State list notation (14.2.4.4.3): each transition is drawn from its own source state
- The `*` state symbol for local transitions (14.2.4.9): a local transition is drawn from the border of its composite state
- The left operand inside a choice's diamond (14.2.4.6): guards are calls, without comparisons
- Hidden decomposition icon of collapsed composite states (14.2.4.4.1, optional in UML): composite states can't be collapsed; they always show their regions
