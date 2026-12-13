# fsm-cli

`fsm`, a command-line tool in Rust for UML state machines (`*.fsm` files, JSON). It has three commands, `fsm check`, the validator, `fsm write`, a code generator with Jinja templates rendered by MiniJinja, and `fsm export`, which draws a machine as SVG or PNG, and is also a library without a file system (JSON in and out). It owns the file format: its description (README.md, "The .fsm file format"), the JSON Schemas (`schemas/`), the reader and the validator, and the test cases (`tests/cases`); and the layout file's, `<Name>.fsm.layout`, which holds a machine's drawing (README.md, "The .fsm.layout file format", `schemas/fsm-layout.schema.json`, `layout.rs`, `tests/cases/layout`). User docs: `README.md`, `docs/CODEGEN.md` (the bundled templates, the code model, the semantics of the generated code) and `docs/UML-CONFORMANCE.md` (only what is supported, different, not defined and not supported by UML).

## Commands

```sh
cargo build                 # target/debug/fsm; `-t ts` finds templates/ through ../../templates
cargo build --release       # target/release/fsm
cargo xtask install         # builds fsm (release) and copies it, with templates/, into $CARGO_HOME/bin (~/.cargo/bin, on the PATH):
                            # xtask/, the repo's tasks, a workspace member run through the alias in .cargo/config.toml
cargo xtask uninstall       # removes fsm and the repo's templates from there, then templates/ if nothing else is left in it
cargo xtask verify <fsm>    # checks a built fsm, templates/ next to it: its version, and that it writes tests/generated
cargo xtask deps            # the crates fsm is built from, as Markdown (a release asset)
cargo build --lib --no-default-features --target wasm32-unknown-unknown   # the library builds without a file system or a process
                            # (the `png` feature, resvg: `svg::png`, which the program requires)
cargo test                  # unit tests (the JSON reader, grammar, front matter, case filters, globs, paths, the
                            # library's requests, arguments), src/combinations.rs (every machine the validator
                            # accepts builds its code model: tests/combinations/Base.fsm with one or two transitions
                            # more, of every kind, between all its vertices; about 20 s, the test profile is optimized), tests/cases.rs (the
                            # test cases, the schemas, and tests/uml-constraints.md: each UML constraint and the
                            # cases showing it), tests/drawings.rs (tests/drawings: machines and their SVG, byte for byte),
                            # tests/generated.rs (tests/generated: what the bundled templates generate for the examples and
                            # docs/conformance, byte for byte), tests/templates.rs (the template language, what sml warns
                            # about and refuses: tests/templates), tests/codemodel.rs (the code model as templates see
                            # it, the model hash: tests/codemodel), tests/behaviour.rs's checks without a compiler
                            # (tests/uml-semantics.md: UML's run-time rules, each with the behaviour scripts showing it;
                            # random machines validated and generated), tests/requirements.rs (docs/REQUIREMENTS.md:
                            # every requirement's evidence exists, every integration test and behaviour script is named
                            # by one, or, a script, by a rule of tests/uml-semantics.md) and tests/cli.rs (the program as
                            # a process)
FSM_UPDATE_CASES=1 cargo test --test cases   # writes tests/cases/*/expected.json: check the change first
FSM_UPDATE_DRAWINGS=1 cargo test --test drawings   # writes tests/drawings/*.svg: check the drawings first
FSM_UPDATE_GENERATED=1 cargo test --test generated   # writes tests/generated: review the diff of the generated code first
FSM_SML_INCLUDE=<folder with boost/sml.hpp> cargo test --test behaviour -- --ignored
                            # the generated C++ and TypeScript compiled and run on the same scripts (tests/behaviour):
                            # they must print the same lines, and tests/behaviour/expected's, never `exception` nor
                            # `stuck`; the machines of the examples, docs/conformance, tests/behaviour/models and
                            # tests/behaviour/semantics (one or a few of UML's run-time rules each), then random machines
                            # (tests/behaviour/random_machines.rs: C++ = TypeScript, not recorded); needs a C++ compiler
                            # (CXX: g++, clang++ or MSVC's cl), tsc (TSC) and node (NODE); FSM_BEHAVIOUR_SANITIZE=1 adds
                            # the address and UB sanitizers (GCC, Clang), FSM_BEHAVIOUR_ONLY=<text> runs only the
                            # machines whose <folder>/<Machine> contains it (models/Outer, random/Fuzz12),
                            # FSM_BEHAVIOUR_RANDOM=<count> runs that many random seeds (default 150)
FSM_UPDATE_BEHAVIOUR=1 FSM_SML_INCLUDE=… cargo test --test behaviour -- --ignored   # writes tests/behaviour/expected: review the diff
cargo clippy --workspace --all-targets
cargo fmt                   # rustfmt.toml: 120 columns
cargo run -- write "tests/cases/examples/*.fsm" -t sml -o <dir>
```

## Architecture

The library (`src/`) holds the pipeline; the program (`src/cli/`) holds the commands and everything that touches the file system.

| Module | |
| --- | --- |
| `cli/main.rs` | `fsm <command>`: dispatch, `-h`, `-v`, usage errors (exit 2), glob expansion, the problems' format. One module per command. |
| `cli/check.rs` | `fsm check`: arguments, validating without generating (and reading the layout files). |
| `cli/export.rs` | `fsm export`: arguments, the layout file's warnings, the image. |
| `cli/write.rs` | `fsm write`: arguments, template lookup (a bare name: `templates/<name>.jinja` next to the executable), writing the files, `--check`. |
| `lib.rs` | The pipeline without a file system: a JSON request (the `.fsm` texts, the template's text) → a JSON response (files, issues, exit code): `run`, `run_json`. Documented in `README.md`, "Library". |
| `generate.rs` | Loading the machines and their submachines through a reader callback (the refusal of old XMI files), validating, rendering; `check`, the problems without generating, and the layout files' as warnings (`fsm check`, the test cases). |
| `layout.rs` | Reading `.fsm.layout` files: the shape (every problem with its line), matching the entries to the model (warnings for those that match nothing), automatic places, every vertex's absolute place and every transition's route (`read_layout`). |
| `geometry.rs` | The drawing's geometry, from the model and `read_layout`'s places: a state's compartments and regions, the shapes' outlines, transition routes and label places, comment anchors, the drawing's bounds. Text width is estimated (`estimate_width`), so drawings don't depend on fonts. |
| `svg.rs` | The drawing as a standalone SVG document (`draw`: a machine's two texts → SVG), and as PNG (`png`, feature `png`: resvg, twice the size, every text in the bundled font, `fonts/`). |
| `json.rs` | A strict JSON reader keeping the line of every value and field, the minimal escapes, the canonical form the model hash is computed from. |
| `format.rs` | Reading `.fsm` files: the shape (every problem with its line), the flat model with ids derived from the names, the lines of the elements, the model hash. |
| `model.rs` | `FsmModel`; `ModelIndex` designates vertices by index in `model.vertices`. A reference that names nothing is a target starting with `UNRESOLVED`. |
| `expressions.rs` | The text grammar. |
| `validation.rs` | The validation rules and their messages; `validate` gives the problems and, for a machine without errors, the machine checked. `goes_on` decides where a compound transition goes on, for the rules and the code model. |
| `checked.rs` | `Checked`, a machine that passed validation: references resolved to indices, texts parsed, where each vertex's compound transitions go on, and every route (what taking a transition, or a fork's, an entry point's or a join's transitions together, exits and enters), worked out by `Router`. Only `validate` builds one; a route it can't work out is a validation error. |
| `codemodel.rs` | `to_code_model()`, from a `Checked` only: it translates, routes included, and decides nothing about the machine's tree. It can't fail (a broken assumption panics, an fsm-cli bug: `src/combinations.rs` looks for them). Generated names (`*`) are no names for the code model. Serialized with serde in camelCase. |
| `tables.rs` | The nested transition tables (`tables` in the code model). |
| `render.rs`, `languages.rs` | Front matter, the MiniJinja environment and its filters and functions, the refusal of `.hbs` templates. |
| `paths.rs` | Resolving and displaying paths (with a current-folder override for the library), globs. |

## Rules

- **Independent:** fsm-cli knows no editor or other tool that uses it. No mention of them, their files or their behavior in the code, messages, templates, schemas, docs, tests or workflows, and nothing read from outside this repo. Tools using fsm-cli follow it (its format description, schemas, test cases and release assets), never the reverse: changing them for those tools' sake is their concern, and their docs say so, not these.
- **No run-time surprises:** a model that passes validation never makes the generated code throw, crash, get stuck, or depend on an arbitrary choice at run time. Any case that could lead there is a validation error, never a warning; where UML allows such a case, the validator restricts it (and `docs/UML-CONFORMANCE.md` lists it under "Differences", saying what would go wrong without the rule). A choice is arbitrary only when its outcomes differ: transitions that would do the same (same target, same actions) leave nothing to chance and aren't an error. A throw in generated code is only a safety net for cases validation already rules out.
- **The format:** fsm-cli owns reading `.fsm` files (`json.rs`, `format.rs`: the problems, their messages and lines, the derived ids), validation (`validation.rs`) and reading `.fsm.layout` files (`layout.rs`). Change the README's format descriptions, the schemas and the test cases with the readers: `tests/cases.rs` checks that the schemas accept every file the readers take and refuse every file they refuse. `expected.json` is written by `fsm` (`FSM_UPDATE_CASES=1`), never by hand.
- **The drawing:** `geometry.rs` and `svg.rs` draw a machine; `tests/drawings` holds machines and their SVG, which other programs that draw them check themselves against. A change of the drawing rewrites them (`FSM_UPDATE_DRAWINGS=1`): check every changed SVG.
- **UML-CONFORMANCE.md** is about the rules against UML 2.5.1 alone, without implementation details or status: update it when the format, validation, the drawing or the generated code's semantics change. Every entry under "Differences" and "Not defined by UML" ends with `Example: [<Name>.png](conformance/<Name>.png) (machine: [<Name>.fsm](conformance/<Name>.fsm))`: a small machine in `docs/conformance/` (`<Name>.fsm`, `<Name>.fsm.layout`, `<Name>.png`), valid unless it shows an error. Colors: green (`#30a46c`) what happens here, gray (`#8b8d98`) what UML would also allow or leaves open, red (`#e5484d`) an error here, and two comments: `here*` (blue, `#0090ff`) says what happens here, `uml*` (gray, or red for a difference) what UML says. The files are formatted as README.md, "Formatting", says, and the picture is `fsm export docs/conformance/<Name>.fsm -o docs/conformance/<Name>.png`. A new entry gets its example.
- **The code model** is documented in `docs/CODEGEN.md` ("Code model reference"); keep it in step with `codemodel.rs` and `tables.rs`, and the sections on the bundled templates in step with `templates/`.
- **The library gives what the program gives:** it must give the program's files and messages, byte for byte (`tests/cli.rs` checks one case). What `lib.rs::run` calls must not touch the file system or the process: it reads through `generate`'s callback and gets the current folder from `paths::set_cwd` (`paths::expand_glob` is the program's only).
- **Ids** are derived from the names as README.md, "Ids", describes: problems, the code model and generated code's traces use them.
- **Old files** (XMI) are refused with their own message. fsm-cli has no XML code.
- **Output:** a change that alters generated files, messages or exit codes is a change of behavior: say so, in the commit and in CHANGELOG.md. `tests/generated` holds what the bundled templates generate for the examples and `docs/conformance`: a change of the templates or the code model rewrites it (`FSM_UPDATE_GENERATED=1`), and its diff, reviewed file by file, is the change of the generated code. Its behaviour is tested by `tests/behaviour.rs`: the C++ and the TypeScript must do the same, line for line; a
  script written by hand (`tests/behaviour/scripts`) says above each step what it must do, and its output is reviewed
  against that and UML; a random script's output is only recorded. A change of the generated code's semantics gets a
  script (with a machine of `tests/behaviour/semantics` when no other shows it), named by its rule in
  `tests/uml-semantics.md`; a rule of UML's chapter 14 that isn't there is a hole. The C++ is compiled with GCC, Clang
  and MSVC by `.github/workflows/behaviour.yml`, in CI and before a release.
- **Requirements:** `docs/REQUIREMENTS.md` lists what `fsm` must do, each requirement with its evidence; a new integration test or behaviour script is named there, under the requirement it verifies, or, a script showing one of UML's run-time rules, by that rule in `tests/uml-semantics.md` (`tests/requirements.rs`). `docs/VALIDATION.md` (for validating `fsm` as a tool) describes the evidence each release comes with: keep it in step with the tests and the release workflow.
- Templates are Jinja only (`.jinja`): `.hbs` is refused with a pointer to the README's "Coming from the Handlebars templates".
- MiniJinja evaluates a `for ... if` filter before the loop's body runs: a `namespace` flag set in the body must be tested inside the loop, not in its filter.
- Templates are data: no filter or function may run code or read files from the template's repository.
- Template-facing names (filters, functions, variables, the `file` block) are documented in `README.md`; update it when they change.
- Out of scope: state machine inheritance/redefinition and the transition-oriented notation.

## Releasing

On a clean, pushed main: set the version in `Cargo.toml` and `Cargo.lock` (`-v` prints `CARGO_PKG_VERSION`), give
CHANGELOG.md's "Unreleased" section the version and the date (`## 0.18.0 (2026-12-11)`), with its changes of behavior
and its known issues, commit "Release <version>", tag `v<version>` and push main and the tag. The tag starts
`.github/workflows/release.yml`: it checks that the tag is the version and that CHANGELOG.md has its section, runs
`cargo test` on Linux, macOS and Windows, the behaviour of the generated code (`behaviour.yml`), builds each platform's executable on that platform and checks it there as it
is shipped (`cargo xtask verify <fsm>`: its version, and what it generates against `tests/generated`), then attaches to
the GitHub Release, with the version's CHANGELOG.md section as its notes:

- a release build per platform (`linux-x64`, `linux-arm64`, `darwin-x64`, `darwin-arm64`, `windows-x64`), each archived as `fsm-<version>-<platform>.tar.gz` (`.zip` on Windows) holding `fsm` (`fsm.exe`) and `templates/` next to it;
- `fsm-templates-<version>.tar.gz` (`templates/`), `fsm-schemas-<version>.tar.gz` (`schemas/`), `fsm-cases-<version>.tar.gz` (`cases/`, from `tests/cases`), `fsm-docs-<version>.tar.gz` (`docs/UML-CONFORMANCE.md` and `docs/conformance/`) and `fsm-dependencies-<version>.md` (`cargo xtask deps`);
- `SHA256SUMS`, and a build provenance attestation of every file (`gh attestation verify <file> -R vincedupuis/fsm-cli`).

A tag can't be reused: if the workflow fails, fix, push and release the next patch version. Check the run with `gh run list -R vincedupuis/fsm-cli`.

Rust (`rust-toolchain.toml`), the runners, the actions (by commit), Boost.SML and TypeScript (`behaviour.yml`) are
pinned: update them on purpose, in their own commit, and say so in CHANGELOG.md.
