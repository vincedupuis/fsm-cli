# Validating fsm as a development tool

For makers of medical device software, or of any software developed under a quality management system, who use `fsm`
to generate code: what `fsm` is meant for, the evidence each release comes with, how to validate it in your own
process, and what stays yours to verify. It follows the usual frame for tools of the software life cycle: ISO 13485
(4.1.6, software used in the quality management system), ISO/TR 80002-2 (validation of such software) and the FDA's
guidance on computer software assurance. `fsm` is not medical device software itself, and nothing here certifies it:
validation is done by you, for your intended use, in your process.

## Intended use

`fsm` reads state machines (`.fsm` files, UML 2.5.1 state machines), validates them against UML's rules and its own
(`docs/UML-CONFORMANCE.md`), and writes source code from them with a template: the bundled `sml` (C++17 for
Boost.SML) and `ts` (TypeScript), or your own. It is deterministic: the same machines, template and `fsm` version give
the same files, byte for byte, on every platform. It runs on a developer's computer or in CI; it is not part of the
device.

Its output is source code that becomes part of your software. A fault in `fsm` can therefore reach the device, through
the code it generates: that is the risk to assess, and why the generated code is verified as your own (below).

## What each release comes with

Each [GitHub Release](https://github.com/vincedupuis/fsm-cli/releases) is built by its workflow
(`.github/workflows/release.yml`) from the tagged commit, with Rust, the runners and the actions pinned (actions by
commit), and holds:

| Evidence | What it shows |
| --- | --- |
| `cargo test` on Linux, macOS and Windows | The unit tests; the test cases of the format and validation (`tests/cases`: every machine with the problems `fsm` reports for it, and `tests/uml-constraints.md`, each UML constraint with the cases showing it refused); every machine the validator accepts builds its code model (`src/combinations.rs`), and random machines it accepts generate with both templates; the templates' language and warnings; the code model; the drawings; the program as a process. |
| `tests/generated` | What the bundled templates generate for every example machine and every machine of `docs/conformance`, byte for byte, with what `fsm` reports. A change of the generated code shows as a diff of these files, reviewed before it is committed (below: who reviews). |
| `cargo xtask verify` | Each shipped executable, on its own platform, as shipped (with its `templates/`): it prints its version and generates what `tests/generated` holds. |
| Behaviour tests (`tests/behaviour.rs`, `.github/workflows/behaviour.yml`: in CI, and before each release, which waits for them) | The generated C++ (GCC and Clang, `-Wall -Wextra -Werror`, with the address and undefined behavior sanitizers; MSVC, `/W4 /WX`) and TypeScript (`tsc --strict`) run the same scripts and must print the same calls and traces, line for line, and those of `tests/behaviour/expected`, without throwing or getting stuck in a step. The scripts are written by hand for the examples, the UML conformance examples and machines written for them, `tests/uml-semantics.md` naming the ones that show each of UML's run-time rules, or made up at random for each machine; random machines the validator accepts run random scripts too. Below: what they can't show. |
| [docs/REQUIREMENTS.md](REQUIREMENTS.md) | What `fsm` must do, each requirement with the tests that verify it (`tests/requirements.rs` checks that every one has evidence). |
| [CHANGELOG.md](../CHANGELOG.md) | Each version's changes of behavior (generated files, messages, exit codes) and its known issues. |
| `SHA256SUMS`, attestations | The SHA-256 of every file, and a build provenance attestation of each, signed by GitHub for the workflow run that built it: `gh attestation verify <file> -R vincedupuis/fsm-cli`. |
| `fsm-dependencies-<version>.md` | The crates `fsm` is built from, with their versions and licenses. |

**Who reviews.** The reviews this document mentions, of the diffs of `tests/generated` and of the expected output of
the scripts written by hand (below), are made by an AI assistant (Claude, by Anthropic), not by a person. If your
process requires a person's review of a tool's verification, make it when you review the evidence (step 3 below).

## Validating it in your process

1. **Pin a version.** Download a release, check it against `SHA256SUMS` and its attestation, and keep the archive under
   configuration management, with the template you use (the bundled one is in the archive's `templates/`).
2. **Record your intended use and its risk:** which template, which features of the machines you use, and where the
   generated code goes in your software (its safety class).
3. **Review the evidence of that release** (above) for what you use: the requirements, the changelog's known issues,
   `tests/generated` for the template, and the expected output of the scripts written by hand for the features you
   use.
4. **Test it in your environment:** run `fsm write` on your own machines and keep the result; `fsm write --check` in your
   CI fails when a generated file is out of date, from its machine or from another version of `fsm` or of the template
   (the first line of every generated file names both). Running the repository's tests on your platform, at the release's
   tag, repeats the release's own checks.
5. **Revalidate on a change:** a new version of `fsm` or of the template. The changelog lists the changes of behavior,
   and regenerating your machines shows what they change in your code.

Your own template is your software: verify the code it generates as below, and keep it under configuration management
with the machines.

## The generated code is yours to verify

The code `fsm` generates is part of your software and goes through your own life cycle (IEC 62304: unit
implementation and verification, integration and system testing) as code you wrote would. `fsm`'s tests show that the
bundled templates generate what they are meant to for the machines tested; they don't show that your machines are
right, or that the code behaves as your device needs. Test the generated code with your machines, through the
interfaces it gives you (actions, conditions, events, the clock), and review the machines themselves.

### What the behaviour tests can't show

Both bundled templates are rendered from the same code model, the machine as `fsm` works it out (what each transition
exits and enters, in which order). Comparing the C++ with the TypeScript finds where a template or its runtime differs
from the other; it can't find an error in the code model, which both would repeat alike. Only expectations reviewed
against UML catch those. The expected output is of two kinds:

- **Reviewed:** the output of the scripts written by hand (`tests/behaviour/scripts`), each step saying above it what
  it must do, `tests/uml-semantics.md` naming the rule of UML it shows. It is reviewed against those comments and UML
  when the script is written or its output changes, by an AI assistant, not by a person (above): a change of the
  generated code's behaviour shows as a diff of these files.
- **Recorded:** the output of the random scripts (`<Machine>-random1.txt`, `-random2.txt`), kept as it was when last
  recorded, not reviewed: it shows that the behaviour didn't change, not that it is right. The random machines' runs
  aren't kept: they show only that the C++ and the TypeScript do the same, without throwing or getting stuck.

### The C++ of the `sml` template

- **Boost.SML is SOUP.** The generated `.cpp` files include `boost/sml.hpp`, which you supply: in your device it is
  software of unknown provenance (IEC 62304, 5.3.3, 7.1.3, 8.1.2), with its version, requirements and known anomalies
  to record. The behaviour tests use Boost.SML 1.2.0.
- **The heap.** The generated code allocates: the machine itself (`std::unique_ptr`), its event queue and the work in
  progress (`std::deque`), the deferred events, the transitions picked and the postconditions to check
  (`std::vector`), the timers' callbacks (`std::function`, `std::shared_ptr`), `activeStates()`'s result
  (`std::vector`), a submachine's trace path (`std::string`) and the message of a choice with no branch to take
  (`std::string`). A project that forbids dynamic allocation after start-up, or where allocation can fail, has to
  account for it.
- **Exceptions.** A terminate pseudostate stops the machine by throwing (`throw Terminated{}`), caught inside the
  machine; a choice with no branch to take throws `std::logic_error`, a safety net for a case validation already rules
  out. The code needs C++ exceptions enabled. A project following MISRA C++ or AUTOSAR C++14, or a Class C unit, has to
  justify both, or write its own template.
- **Coding standards** are not checked: the behaviour tests compile the code with GCC and Clang (`-Wall -Wextra
  -Werror`) and MSVC (`/W4 /WX`), not against MISRA or another standard. Run your own static analysis on it.

## Known issues

Each version's known issues are in [CHANGELOG.md](../CHANGELOG.md), under "Known issues": read them for the version you
use.
