# Requirements

What `fsm` must do, requirement by requirement, with the evidence that it does: the tests, test cases and expected
files that verify each one. For validating `fsm` as a tool ([VALIDATION.md](VALIDATION.md)); the user documentation
is the README, `docs/CODEGEN.md` and `docs/UML-CONFORMANCE.md`.

Each `###` heading is a requirement, `<ID>: <title>`, followed by its statement and its evidence: a `Verified by:`
line, then one line per item, `` - `<evidence>` ``, with what it shows after a colon when that helps. An item is a test,
`<file>::<function>` (an integration test in `tests/`, or a unit test in `src/`), or a file or folder of the repository
(test cases, expected files, scripts). The IDs' prefixes:

- `FMT`: reading the `.fsm` and `.fsm.layout` files;
- `VAL`: validation;
- `CLI`: the program's commands, and the library that gives what they give;
- `TPL`: templates;
- `GEN`: the generated files;
- `SEM`: what the generated code does when it runs.

`tests/requirements.rs` fails when a requirement has no evidence, names a test that isn't one or a file that doesn't
exist, or when an integration test (`#[test]` in `tests/*.rs`) or a script of `tests/behaviour/scripts` isn't named by
any requirement; a script named by a rule of `tests/uml-semantics.md`, which SEM-11 names, is named too. An ID is never
reused: a requirement dropped leaves its ID unused.

## Files

### FMT-1: The .fsm format
`fsm` reads `.fsm` files as README.md, "The .fsm file format", describes, and refuses every other text: a text that
isn't JSON, an unknown or missing field, a value of the wrong type. It reports every problem of a file, each at its
line, and generates nothing from a file with one.
Verified by:
- `tests/cases.rs::expected_problems`: every case with the problems `fsm check` reports, byte for byte
- `tests/cases/shape`: every kind of shape error
- `tests/cli.rs::problems_with_file_and_line`
- `src/json.rs::values_and_lines`
- `src/json.rs::errors`
- `src/json.rs::quotes_and_numbers`
- `src/lib.rs::reads_files_with_crlf_line_ends`

### FMT-2: The schemas agree with the readers
The JSON Schemas of `schemas/` accept every file the readers take and refuse every file they refuse.
Verified by:
- `tests/cases.rs::the_model_schema_agrees_with_the_reader`
- `tests/cases.rs::the_layout_schema_agrees_with_the_reader`

### FMT-3: The .fsm.layout format
`fsm` reads a machine's layout file as README.md, "The .fsm.layout file format", describes. Its problems, and its
entries that match nothing in the model, are warnings: they never stop validation or generation.
Verified by:
- `tests/cases/layout`
- `tests/cases.rs::expected_problems`
- `tests/cli.rs::export_draws_svg_and_png`: a layout entry that matches nothing is a warning

### FMT-4: Old files are refused
A file in the old XMI format is refused with its own message, named also when a machine uses it as a submachine, and
nothing is generated.
Verified by:
- `tests/cli.rs::old_files_are_refused`
- `tests/cli.rs::check_validates_without_writing`

### FMT-5: The text grammar
Behaviors are argument-less calls separated by `;`; conditions combine calls and state tests `in(<state>)` with `!`,
`&&`, `||` and parentheses, `else` only on choice and junction branches; triggers are event names or
`after(<number><ms|s|m|h>)`. Any other text is an error.
Verified by:
- `src/expressions.rs::actions`
- `src/expressions.rs::conditions`
- `src/expressions.rs::state_tests_in_conditions`
- `src/expressions.rs::triggers`
- `src/expressions.rs::deferrable_events`
- `tests/cases/rules`

### FMT-6: The model hash
A machine's model hash is computed from its content (the JSON value, without `$schema`), not from its text:
line ends, indentation, field order and escapes don't change it; every change of the model does.
Verified by:
- `tests/cli.rs::write_and_check`
- `tests/codemodel.rs::the_model_hash_changes_with_the_model_and_not_with_the_formatting`
- `src/sha256.rs::fips_180_4_vectors`

## Validation

### VAL-1: UML's constraints
`fsm` refuses every machine that breaks a constraint of UML 2.5.1, chapter 14, on a state machine's structure, or the
format can't express it, as `tests/uml-constraints.md` lists them, each with the cases showing it.
Verified by:
- `tests/cases.rs::uml_constraints`
- `tests/uml-constraints.md`

### VAL-2: fsm's own rules
`fsm` refuses, as errors, the machines that `docs/UML-CONFORMANCE.md` ("Differences") rules out beyond UML, among them
every case that could make the generated code throw, get stuck or depend on an arbitrary choice at run time. Each rule
a file can break has a case.
Verified by:
- `tests/cases/rules`
- `tests/cases.rs::expected_problems`
- `src/validation.rs::choices_leading_to_each_other`
- `src/validation.rs::choice_targeting_itself`
- `src/validation.rs::unnamed_junction_and_choice`
- `src/validation.rs::one_issue_for_cycles_sharing_pseudostates`
- `src/validation.rs::loops_through_states_and_machine_entry_points`

### VAL-3: Submachines
A machine's submachines are read with it, from the files its submachine states name; their problems are reported in
their own files, at their lines, and a missing or unreadable file is an error.
Verified by:
- `tests/cases/submachines`
- `src/lib.rs::problems_of_a_submachine_at_their_lines`
- `src/lib.rs::a_submachine_point_named_like_its_initial_pseudostate`
- `src/lib.rs::missing_files_and_bad_requests`

### VAL-4: A valid machine can be generated
Every machine the validator accepts builds its code model: no machine that passes validation makes the code generator
fail.
Verified by:
- `src/combinations.rs::one_transition_more`
- `src/combinations.rs::two_transitions_more`
- `tests/behaviour.rs::random_machines_are_refused_or_generated`: random machines, with submachines, of both kinds,
  validated and generated with both templates

### VAL-5: Errors stop generation
A machine with an error generates nothing: `fsm write` reports the problems, writes no file and exits with 1.
Warnings don't stop it.
Verified by:
- `tests/cli.rs::problems_with_file_and_line`
- `tests/cli.rs::old_files_are_refused`
- `tests/generated`: each machine's `issues.txt`, with the errors for which nothing was generated

## Commands

### CLI-1: Commands, usage and exit codes
`fsm` has the commands `check`, `write` and `export`, `-h` and `-v`. Exit codes: 0 success, 1 errors in the machines
or the template (with `write --check`, files missing or out of date), 2 bad usage, with a message naming the help.
Verified by:
- `tests/cli.rs::commands`
- `src/cli/main.rs::commands`
- `src/cli/check.rs::arguments`
- `src/cli/write.rs::arguments`
- `src/cli/export.rs::arguments`

### CLI-2: fsm check
`fsm check` reports the problems `fsm write` would report, and writes nothing.
Verified by:
- `tests/cli.rs::check_validates_without_writing`

### CLI-3: Paths and globs
Machines are named by paths or globs (`"models/**/*.fsm"`), resolved the same way on every platform, Windows paths
included; a glob that matches nothing is a usage error.
Verified by:
- `src/paths.rs::globs`
- `src/paths.rs::resolving`
- `src/paths.rs::resolving_windows_paths`
- `tests/cli.rs::check_validates_without_writing`

### CLI-4: fsm write --check
`fsm write --check` writes nothing and reports each generated file that is missing, or that doesn't hold its model
hash or generator hash, as an error at the line of the hash in the file it would write. The template's line ends
don't change the generator hash.
Verified by:
- `tests/cli.rs::write_and_check`

### CLI-5: fsm export
`fsm export` draws a machine, with its layout file, as SVG or as PNG (twice the size, every text in the bundled font).
Every machine that can be read is drawn, broken or not.
Verified by:
- `tests/cli.rs::export_draws_svg_and_png`
- `tests/drawings.rs::draws_the_machines_as_their_svg`
- `tests/drawings`: machines and their SVG, byte for byte
- `tests/cases.rs::every_case_draws`
- `src/svg.rs::png_draws_text_in_its_font`
- `src/svg.rs::png_falls_back_for_one_character_only`

### CLI-6: The library gives what the program gives
The library (JSON in and out, no file system) gives the files and the messages `fsm write` gives, byte for byte, with
each file's model hash and generator hash.
Verified by:
- `tests/cli.rs::write_and_check`
- `tests/generated.rs::generates_the_expected_code`: the library's files and messages; `cargo xtask verify` checks the program's against the same files
- `src/lib.rs::generates_from_the_request_files`
- `src/lib.rs::json_interface`
- `src/lib.rs::missing_files_and_bad_requests`

## Templates

### TPL-1: Jinja templates
Templates are Jinja, with a front matter (language settings, options), the filters and functions README.md, "Writing
a template", lists, and `file` blocks: one template writes several files, at paths inside the output folder.
Verified by:
- `src/render.rs::front_matter`
- `src/render.rs::case_conversions`
- `src/render.rs::output_paths`
- `tests/generated`: one machine, several files
- `tests/templates.rs::front_matter_is_the_config_variable`
- `tests/templates.rs::guards_follow_the_language_and_keep_precedence`
- `tests/templates.rs::one_template_writes_many_files`
- `tests/templates.rs::file_names_outside_the_output_folder_are_refused`

### TPL-2: Handlebars templates are refused
A Handlebars template (`.hbs`) is refused with its own message, pointing to README.md, "Coming from the Handlebars
templates", and nothing is written.
Verified by:
- `tests/cli.rs::handlebars_templates_are_refused`
- `src/render.rs::handlebars_refused`
- `src/cli/write.rs::handlebars_templates`

### TPL-3: The generator variable
Templates get `generator`: `name`, `version` (fsm's), `template` (the template's file name), `templateHash` and `hash`
(fsm's version and the template's text, line ends normalized).
Verified by:
- `src/lib.rs::generates_from_the_request_files`
- `tests/cli.rs::write_and_check`

### TPL-4: Warnings and errors of a template
A template reports problems with `warn()` and `error()`, at the element it names: a warning is reported and the
generation goes on; an error is reported, and nothing is written.
Verified by:
- `tests/templates.rs::warn_and_error_report_issues_and_errors_stop_the_generation`

### TPL-5: What the sml template reports
The `sml` template warns where the generated code works around a feature Boost.SML lacks (entry and exit points, forks,
joins, local transitions, transitions into and out of a composite state's inside), on each transition taking such a
way and only there, and fails where Boost.SML can't run the machine or a name wouldn't compile.
Verified by:
- `tests/templates.rs::sml_warns_where_the_generated_code_works_around_boost_sml`
- `tests/templates.rs::sml_warns_about_each_transitions_own_way_not_about_default_entries_it_does_not_take`
- `tests/templates.rs::sml_warns_about_a_ways_into_a_composite_states_inside_when_another_way_goes_through_a_fork`
- `tests/templates.rs::sml_warns_about_every_transition_sharing_a_route_not_only_the_first`
- `tests/templates.rs::sml_warns_about_a_regions_default_entry_on_its_initial_transition_not_on_the_entry_points_routing_through_it`
- `tests/templates.rs::sml_does_not_warn_when_orthogonal_regions_react_to_the_same_event_with_guards`
- `tests/templates.rs::sml_refuses_what_boost_sml_cannot_run_and_names_that_would_not_compile`

### TPL-6: The code model
Templates get the code model `docs/CODEGEN.md` ("Code model reference") describes, among it each transition's `via`:
the pseudostates it goes through, one way per path through junctions, every branch of a choice.
Verified by:
- `tests/codemodel.rs::code_model_of_media_player`
- `tests/codemodel.rs::a_default_entry_through_a_fork_adds_nothing_to_the_via_of_other_transitions`
- `tests/codemodel.rs::each_way_through_a_junction_has_its_own_via`
- `tests/codemodel.rs::a_choice_has_the_via_of_all_its_branches_and_each_branch_its_own`

## Generated files

### GEN-1: Deterministic output
The same machines, template and `fsm` version give the same files and messages, byte for byte, on every platform.
What the bundled templates generate for the examples and `docs/conformance` is kept, reviewed (VALIDATION.md, "Who
reviews"), in `tests/generated`; each shipped executable is checked against it on its own platform before a release
(`cargo xtask verify`).
Verified by:
- `tests/generated.rs::generates_the_expected_code`
- `tests/generated.rs::no_leftover_expectations`
- `tests/generated`
- `.github/workflows/release.yml`: `cargo xtask verify` on each platform

### GEN-2: Generated files name their generator
Every file the bundled templates generate starts with a line naming fsm's version, the machine's file, the template,
the model hash and the generator hash (shared files: the generator hash only), and says that it must not be edited.
Verified by:
- `tests/generated`
- `tests/cli.rs::write_and_check`
- `tests/codemodel.rs::each_generated_file_carries_the_model_hash_of_its_own_file`: a machine and its submachine

### GEN-3: The generated code compiles cleanly
The C++ of the `sml` template compiles as C++17 without warnings, with GCC and Clang (`-Wall -Wextra -Werror`) and
MSVC (`/W4 /WX`), with Boost.SML 1.2.0; the TypeScript of the `ts` template compiles with `tsc --strict`; machines with
submachine states included.
Verified by:
- `tests/behaviour.rs::the_cpp_and_the_typescript_behave_as_expected`
- `.github/workflows/behaviour.yml`: GCC, Clang and MSVC
- `tests/behaviour/scripts/examples/Order-checkout.script`: a machine with a submachine state

### GEN-4: One clock for the C++ machines
The C++ of the `sml` template writes `FsmTimers.h` once, shared by every machine generated with it; a machine and its
submachines run their time events through the `FsmTimers` it is given.
Verified by:
- `tests/templates.rs::sml_shares_fsm_timers_h_and_passes_it_on_to_submachines_with_time_events`
- `tests/behaviour/scripts/semantics/ClockHost-submachine-runs-timers-through.script`: a submachine's timers, through
  its parent's clock, cancelled when it is left

## Semantics of the generated code

### SEM-1: Both templates behave the same
The C++ and the TypeScript generated for a machine make the same calls, in the same order, and have the same active
states, after every step of the same script, never throw (an `exception` line fails the test) and never get stuck in
a step (`stuck`); with the address and undefined behavior sanitizers, the C++ runs without a finding. So do random
machines the validator accepts, of both kinds, with submachines, of which a behavioral one never reports a constraint
violation.
Verified by:
- `tests/behaviour.rs::the_cpp_and_the_typescript_behave_as_expected`
- `tests/behaviour/expected`: every run, recorded
- `tests/behaviour/random_machines.rs`: the random machines, from seeds

### SEM-2: Run to completion, entering and exiting
Events are taken one at a time, each to completion; a transition exits innermost first, runs its effect, then enters
outermost first, regions in their order, with entry and exit behaviors, initial transitions, internal transitions,
choices and exit points as docs/CODEGEN.md, "Semantics of the generated code", says. A machine without an initial
pseudostate is started through its entry points only. Stopping the machine leaves every state; resuming it enters
them again.
Verified by:
- `tests/behaviour/scripts/examples/MediaPlayer-playback.script`
- `tests/behaviour/scripts/semantics/EntryOnly-entry-points-only.script`
- `tests/behaviour/scripts/semantics/ForkOut-fork-whose-targets-outside.script`
- `tests/behaviour/scripts/semantics/LeaveOwn-local-transition-exit-point.script`
- `tests/behaviour/scripts/semantics/Nested-stop-leaves-every-state.script`

### SEM-3: Time events
Time events run on the injected clock: armed when their state is entered, cancelled when it is left, fired once their
delay has passed.
Verified by:
- `tests/behaviour/scripts/examples/MediaPlayer-playback.script`
- `tests/behaviour/scripts/models/Worker-terminate.script`

### SEM-4: Do activities
A state's do activities start after its entry behavior; leaving the state, or terminating the machine, stops those
still running, before its exit behavior. `activityDone()` reports an activity's end, once: a state completes once all
its activities have ended, and an activity that has ended isn't stopped.
Verified by:
- `tests/behaviour/scripts/examples/MediaPlayer-playback.script`
- `tests/behaviour/scripts/models/Outer-terminate.script`: a state completing once its activities have ended
- `tests/behaviour/scripts/models/Outer-ended.script`: a state with two activities, one reported twice, and terminating
  after one has ended
- `tests/behaviour/scripts/models/Worker-ended.script`: leaving states whose activities have ended, and terminating
- `tests/behaviour/scripts/semantics/Twice-listed-twice.script`: an activity listed twice is started, stopped and
  awaited once

### SEM-5: History
A history pseudostate restores the last active substates, without the initial transition, at the depth of its kind.
Verified by:
- `tests/behaviour/scripts/examples/MediaPlayer-playback.script`: deep history
- `tests/behaviour/scripts/conformance/InitialHistory-history.script`: shallow history, its default transition, and
  default entry beside it

### SEM-6: Submachines
A submachine state runs its machine: started by default or through an entry point, left through an exit point, and
completing when its machine finishes. A machine used as a submachine also runs on its own, started through its entry
points, telling its listener when it leaves through an exit point.
Verified by:
- `tests/behaviour/scripts/examples/Order-checkout.script`
- `tests/behaviour/scripts/examples/Order-names-submachine-submachine-states.script`: a submachine named, in its calls
  and traces, by the submachine states leading to it
- `tests/behaviour/scripts/examples/Payment-entry-points-exit-points.script`: a submachine on its own
- `tests/behaviour/scripts/models/Outer-terminate.script`

### SEM-7: Terminate
Reaching a terminate pseudostate, also inside a composite state or a submachine, stops the outermost machine: the
transition leaves its source, the do activities still running are aborted without exit behaviors, `onTerminate()` is
called, and later events, time events and stopping the machine do nothing.
Verified by:
- `tests/behaviour/scripts/models/Worker-terminate.script`
- `tests/behaviour/scripts/models/Outer-terminate.script`

### SEM-8: Deferred events
An event that an active state defers, and that no transition takes, is kept, and dispatched again after the next
change of state; a deferring state has priority over the transitions of the states around it. An event that a
transition of another region takes is consumed, not kept.
Verified by:
- `tests/behaviour/scripts/conformance/DeferEnclosing-deferral.script`
- `tests/behaviour/scripts/conformance/DeferRegions-consumed.script`

### SEM-9: Joins
A join fires when all its source states are active and completed; a source's completion waits at the join until then.
Verified by:
- `tests/behaviour/scripts/conformance/Joins-join.script`

### SEM-10: Protocol state machines
In a protocol state machine, preconditions select transitions; an event that finds no transition, because a
precondition is false or because no transition of the active states takes it, is a protocol violation, reported with
the transition's label or the event's name, and changes nothing. Completion transitions and time events are never a
violation.
Verified by:
- `tests/behaviour/scripts/conformance/DoorProtocol-violation.script`
- `tests/behaviour/scripts/conformance/ProtocolTriggers-time.script`
- `tests/behaviour/scripts/semantics/Contract-protocol-machines-several-regions.script`: with several regions, an event
  is a violation only when no region takes it

### SEM-11: UML's run-time rules
The generated code does what UML 2.5.1, chapter 14, says a state machine does when it runs, rule by rule as
`tests/uml-semantics.md` lists them, each with the scripts showing it; where UML leaves the semantics undefined, what
`docs/UML-CONFORMANCE.md` ("Not defined by UML") says.
Verified by:
- `tests/uml-semantics.md`: the rules and their scripts
- `tests/behaviour.rs::uml_semantics`: every rule names scripts that exist, and every point of "Not defined by UML" is
  a rule
- `tests/behaviour.rs::the_cpp_and_the_typescript_behave_as_expected`: runs the scripts

### SEM-12: Traces
The generated code reports what the machine does through its trace hook, as docs/CODEGEN.md, "Tracing", says: each
event processed, each state entered and left, and each transition of a compound transition taken, with the ids of the
`.fsm` file. Both templates report the same, line for line. The hook is optional: without it, the machine runs the
same.
Verified by:
- `tests/behaviour/scripts/semantics/Traced-reports-events-states-entered.script`
- `tests/behaviour/scripts/examples/Order-untraced.script`: without the hook, a submachine's traces included
- `tests/behaviour/expected`: every run, its traces included
