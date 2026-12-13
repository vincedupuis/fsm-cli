# Tests

`cargo test` runs them all, except the run of the generated code (`behaviour.rs`, below), which needs a C++ compiler and
`tsc`. `docs/REQUIREMENTS.md` names them requirement by requirement, and `docs/VALIDATION.md` says what each shows.

| What is checked | Files | Test | Expected output rewritten with |
| --- | --- | --- | --- |
| Reading and validating machines: the problems `fsm check` reports | `cases/` ([README](cases/README.md)) | `cases.rs` | `FSM_UPDATE_CASES=1` |
| Each UML constraint, with the cases showing it refused | `uml-constraints.md` | `cases.rs` | |
| Every machine the validator accepts builds its code model | `combinations/` | `src/combinations.rs` | |
| The drawing: the SVG `fsm export` draws | `drawings/` ([README](drawings/README.md)) | `drawings.rs` | `FSM_UPDATE_DRAWINGS=1` |
| The code the bundled templates write, byte for byte | `generated/` | `generated.rs` | `FSM_UPDATE_GENERATED=1` |
| The template language, what `sml` warns about and refuses | `templates/` | `templates.rs` | |
| The code model as templates see it, the model hash | `codemodel/` | `codemodel.rs` | |
| The generated code's behaviour: compiled, and run on scripts | `behaviour/` (below) | `behaviour.rs` | `FSM_UPDATE_BEHAVIOUR=1` |
| Each of UML's run-time rules, with the scripts showing it | `uml-semantics.md` | `behaviour.rs` | |
| Every requirement has its evidence | `../docs/REQUIREMENTS.md` | `requirements.rs` | |
| The program as a process: arguments, files, messages, exit codes | | `cli.rs` | |
| Functions and modules, one by one | | unit tests in `src/` | |

## Behaviour

Each machine is generated with `sml` (C++) and `ts` (TypeScript), both are compiled and run the same scripts, and they
must print the same lines, the expected ones.

- A **script** (`behaviour/scripts/<folder>/<Machine>-<name>.script`) is the steps sent to a machine: start it, send an
  event, set a condition, advance the clock, end a do activity, stop it, resume it. A script written by hand says
  above each step what it must do.
- Its **transcript** (`behaviour/expected/<folder>/<Machine>-<name>.txt`) is what the code printed for each step: the
  calls, the traces, the active states. A hand-written script's transcript is reviewed against its comments and UML
  (`docs/VALIDATION.md`, "Who reviews"). The scripts `<Machine>-random1` and `-random2` are made up from fixed seeds:
  their transcripts are recorded, not reviewed.
- The machines: the examples (`cases/examples`), `docs/conformance`, `behaviour/models` and `behaviour/semantics` (one
  or a few of UML's run-time rules each); then random machines (`behaviour/random_machines.rs`), run on random
  scripts, whose transcripts aren't kept.
- `behaviour/harness-sml.jinja`, `harness-ts.jinja`, `harness.h` and `harness.ts` run a script on the generated code.

Run it with `FSM_SML_INCLUDE=<folder with boost/sml.hpp> cargo test --test behaviour -- --ignored`; the first comment
of `behaviour.rs` lists its settings and the scripts' commands.
