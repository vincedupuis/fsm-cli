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
any requirement. An ID is never reused: a requirement dropped leaves its ID unused.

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
indentation, field order and escapes don't change it.
Verified by:
- `tests/cli.rs::write_and_check`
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

## Generated files

### GEN-1: Deterministic output
The same machines, template and `fsm` version give the same files and messages, byte for byte, on every platform.
What the bundled templates generate for the examples and `docs/conformance` is kept, reviewed, in `tests/generated`;
each shipped executable is checked against it on its own platform before a release (`cargo xtask verify`).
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

### GEN-3: The generated code compiles cleanly
The C++ of the `sml` template compiles as C++17 with GCC and Clang without warnings (`-Wall -Wextra -Werror`), with
Boost.SML 1.2.0; the TypeScript of the `ts` template compiles with `tsc --strict`; machines with submachine states
included.
Verified by:
- `tests/behaviour.rs::the_cpp_and_the_typescript_behave_as_expected`
- `tests/behaviour/scripts/examples/Order-checkout.script`: a machine with a submachine state

## Semantics of the generated code

### SEM-1: Both templates behave the same
The C++ and the TypeScript generated for a machine make the same calls, in the same order, and have the same active
states, after every step of the same script, and never throw (an `exception` line fails the test); with the address
and undefined behavior sanitizers, the C++ runs without a finding.
Verified by:
- `tests/behaviour.rs::the_cpp_and_the_typescript_behave_as_expected`
- `tests/behaviour/expected`: every run, recorded

### SEM-2: Run to completion, entering and exiting
Events are taken one at a time, each to completion; a transition exits innermost first, runs its effect, then enters
outermost first, regions in their order, with entry and exit behaviors, initial transitions, internal transitions,
choices and exit points as docs/CODEGEN.md, "Semantics of the generated code", says.
Verified by:
- `tests/behaviour/scripts/examples/MediaPlayer-playback.script`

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

### SEM-5: History
A history pseudostate restores the last active substates, without the initial transition, at the depth of its kind.
Verified by:
- `tests/behaviour/scripts/examples/MediaPlayer-playback.script`: deep history
- `tests/behaviour/scripts/conformance/InitialHistory-history.script`: shallow history, its default transition, and
  default entry beside it

### SEM-6: Submachines
A submachine state runs its machine: started by default or through an entry point, left through an exit point, and
completing when its machine finishes.
Verified by:
- `tests/behaviour/scripts/examples/Order-checkout.script`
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
