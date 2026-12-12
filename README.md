# fsm-cli

`fsm`, a command-line tool for UML 2.5.1 state machines (`.fsm` files, JSON: see [The .fsm file format](#the-fsm-file-format)). `fsm check` validates them; `fsm write` generates code from them with [Jinja](https://jinja.palletsprojects.com/) templates, rendered by [MiniJinja](https://github.com/mitsuhiko/minijinja). One template can write any number of files, in any language. `fsm export` draws them as SVG or PNG images.

It validates the machines, then builds the code model, the language-neutral description of a machine that templates print ([docs/CODEGEN.md](docs/CODEGEN.md)). The same pipeline is a [library](#library), without a file system, for any host that passes it the files' texts. The file format, and the layout file's that holds a machine's drawing, are defined here: their description below, their JSON Schemas (`schemas/`) and their test cases (`tests/cases`, the files with the problems `fsm` reports for them), which other readers of the format can check themselves against. What it supports of UML 2.5.1, where it differs, and what it does where UML leaves the choice open: [docs/UML-CONFORMANCE.md](docs/UML-CONFORMANCE.md).

- [Building](#building)
- [Usage](#usage)
- [The .fsm file format](#the-fsm-file-format)
- [The .fsm.layout file format](#the-fsmlayout-file-format)
- [Bundled templates](#bundled-templates)
- [Writing a template](#writing-a-template)
- [Library](#library)
- [Coming from the Handlebars templates](#coming-from-the-handlebars-templates)

## Building

```sh
cargo build --release      # target/release/fsm
cargo test
cargo xtask install        # builds fsm and installs it, with templates/ next to it, in Cargo's bin folder (~/.cargo/bin)
cargo xtask uninstall      # removes them (only the repo's templates; templates/ when nothing else is left in it)
```

The program is a single executable without dependencies. A library user that doesn't draw PNG images (`svg::png`) can leave out the `png` feature (`default-features = false`), which the program needs. Templates are files, not built into it: ship it with the `templates/` folder next to it, where `-t <name>` finds them.

Prebuilt executables for Linux and macOS (x64, arm64) and Windows (x64), each with its `templates/` folder, are on the [Releases](https://github.com/vincedupuis/fsm-cli/releases) page (`fsm-<version>-<platform>.tar.gz`, `.zip` on Windows), with the templates alone (`fsm-templates-<version>.tar.gz`), the JSON Schemas (`fsm-schemas-<version>.tar.gz`), the test cases of the format (`fsm-cases-<version>.tar.gz`), the UML conformance with its examples (`fsm-docs-<version>.tar.gz`: `docs/UML-CONFORMANCE.md`, `docs/conformance/`) and the crates `fsm` is built from (`fsm-dependencies-<version>.md`). `SHA256SUMS` holds the SHA-256 of every file, and each has a build provenance attestation: `gh attestation verify <file> -R vincedupuis/fsm-cli`. What changed in each version, and its known issues: [CHANGELOG.md](CHANGELOG.md). To validate `fsm` as a tool of a regulated development process (medical device software, for instance): [docs/VALIDATION.md](docs/VALIDATION.md).

## Usage

```sh
fsm <command> [options]
fsm --help                 # the commands
fsm <command> --help       # the options of a command
fsm --version
```

A missing or unknown command is bad usage (exit code `2`).

### fsm check

```sh
fsm check <files...> [--no-layout]
```

Validates the machines and the machines their submachine states use, without generating anything: it reports the problems `fsm write` would report, in the same format, and the files it would refuse (missing, or in the old format), and writes nothing. It also reads each machine's [layout file](#the-fsmlayout-file-format), when it has one, and reports its problems as warnings, unless `--no-layout` is given. Files can be glob patterns, as for `fsm write`.

```sh
fsm check "models/**/*.fsm"
```

- Exit codes: `0` no errors (warnings are reported too), `1` errors in the machines, `2` bad usage.
- A machine `fsm check` accepts is one `fsm write` generates code for, with any template that can express it.

### fsm export

```sh
fsm export <file> --out <image>
```

Draws a machine as an image, in UML's notation, with the places of its [layout file](#the-fsmlayout-file-format) when it has one: elements without a place are placed automatically, and the layout file's problems are reported as warnings. The machine needn't be valid: a transition whose target names nothing ends in a marker.

```sh
fsm export models/Order.fsm -o docs/Order.svg
fsm export models/Order.fsm -o docs/Order.png
```

- `-o, --out <image>`: the image to write, `.svg` or `.png`. A PNG is drawn at twice the SVG's size (at most 16384 pixels a side), its text in the font bundled with `fsm` ([fonts/](fonts/README.md), Arial's widths), so that it is the same on every computer (characters that font lacks, such as Chinese, come from the system's fonts); the SVG names its fonts (`-apple-system, "Segoe UI", Helvetica, Arial, sans-serif`) and its viewer draws them.
- Text is measured with an estimate, the same on every system, so the drawing doesn't depend on the fonts installed.
- `tests/drawings` holds machines and the SVG `fsm export` draws for them, which other programs that draw them can check themselves against.
- Exit codes: `0` written, `1` the file can't be read (missing, not JSON, the wrong shape, or in the old format) or the image can't be written, `2` bad usage.

### fsm write

```sh
fsm write <files...> --template <template> [--out <folder>] [--check]
```

| Option | |
| --- | --- |
| `-t, --template <file>` | Template file (`.jinja`). A bare name such as `ts` means `templates/ts.jinja` next to the program (or, for `cargo run`, in this folder). |
| `-o, --out <folder>` | Output folder (default: current folder). |
| `--check` | Write nothing: report the files of the output folder that are missing or out of date (see below). |
| `-h, --help` | |

```sh
fsm write "models/**/*.fsm" -t sml -o src/generated
```

- The machines are read and validated first. Nothing is generated when a file isn't valid JSON, has the wrong shape or has validation errors: every problem is reported with its file and line. Warnings are reported too.
- Files in the old format (XMI, see [The old format](#the-old-format)) are refused: `fsm: Order.fsm is in the old XMI format: fsm reads the JSON format only.` The same when a machine uses a submachine file still in the old format; the message names that file.
- Machines used by submachine states are read and validated too, but only the given files are generated. Generate the submachines' files as well, e.g. with `"models/*.fsm"`.
- Quote glob patterns (`*`, `?`, `[...]`, `**`): the program expands them itself, the same in bash, zsh, PowerShell and cmd.
- Problems, including the warnings and errors a template reports, are printed to stderr as `file:line: severity: message`, which editors' problem matchers and CI logs understand.
- Exit codes: `0` success, `1` errors in the machines or the template (with `--check`, also files missing or out of date), `2` bad usage.
- Generated files are always overwritten.
- Handlebars templates (`.hbs`) are refused: see [Coming from the Handlebars templates](#coming-from-the-handlebars-templates).
- `--check` writes nothing: it renders the template in memory and checks the output folder instead, for instance as a CI step that fails when someone changed a model without regenerating its code. The model hash is computed from the model's content (the JSON value, without `$schema`), not from the file's text: reformatting a file changes nothing. Every file the template generates and writes the machine's `machine.modelHash` or the generator's `generator.hash` in is reported as up to date (stdout) when the file in the folder holds the same hashes, and as an error (stderr, `file:line: error: …`) when it is missing or holds another hash. `generator.hash` changes with fsm's version and the template's text (not its line ends): with the bundled templates, which write both hashes, a file generated by another version of `fsm` or of the template is out of date too, and so is a shared file such as the `sml` template's `FsmTimers.h`, which holds the generator hash only. Files without either hash aren't checked, and only the hashes are compared, not the rest of the content. A machine's files carry its own model hash only, while a change to a submachine can also change the files of the machines that use it (their events include the submachine's): check the submachines' files too, e.g. with `"models/*.fsm"`, and regenerate them all.

## The .fsm file format

A state machine is a `<Name>.fsm` file, in JSON (UTF-8 without a byte order mark, LF line ends, CRLF accepted when reading, 2-space indentation, a newline at the end). It is meant to be read and edited by hand, and holds no ids: elements are identified by their names.

Its JSON Schema is [`schemas/fsm.schema.json`](schemas/fsm.schema.json) (draft-07): an editor that knows it checks and completes the files as you type. A file may name its schema in a top-level `$schema` field, which readers ignore and writers needn't keep. The schema can't see one problem: a field given twice in one object, which `fsm` reports too.

Fields are listed in the order they are written. `version`, `name` and `type` are always written; the other fields only when they have content (an empty text or list is never written, with one exception below).

**The machine** (the top-level object):

| Field | |
| --- | --- |
| `version` | The version of the format: the number `1`. Required, first. Earlier files name it `format`: read the same way, never written. |
| `name` | The machine's name. Required. |
| `type` | `"behavioral"` or `"protocol"`. Required. |
| `context` | The name of the classifier (a class, a component…) the machine belongs to: not an interface. |
| `documentation` | Text. |
| `points` | The machine's own entry and exit points, which the states using it as a submachine connect to (list of points). |
| the region fields, or `regions` | Its content (below). |

**Region fields**, used by the machine or a state with one unnamed region, and by each item of `regions`:

| Field | |
| --- | --- |
| `initial` | The initial pseudostate and its transition: `{ "target": <reference>, "action": <text> }`, `action` optional. |
| `history` | A shallow history pseudostate, with its default transition: `{ "target": <reference>, "action": <text> }`, both optional. |
| `deepHistory` | A deep history pseudostate, the same way. |
| `elements` | The region's elements (list). A composite state whose only region is empty writes `"elements": []`, so that it stays composite. |

**`regions`**: a list of regions, each `{ "name": <text>, …region fields }`, `name` required: two or more (orthogonal regions, of a state: a machine has one region), or a single named region. A state or machine with one unnamed region writes its region fields directly instead. `regions` and the region fields can't be used together.

**Elements** (items of `elements`): `name` and `type` (required), then by type:

| `type` | Fields |
| --- | --- |
| `"state"` | `stereotype`, `submachine`, `entry`, `do`, `exit`, `defer`, `invariant`, `transitions`, `points`, then the region fields or `regions`. |
| `"choice"`, `"junction"`, `"fork"`, `"join"` | `transitions` |
| `"final"`, `"terminate"` | none |
| `"comment"` | `text`, `anchors` |

**Points** (items of `points`): `name` and `type` (`"entryPoint"` or `"exitPoint"`), both required, and `transitions`. On a state: its entry and exit points. On a submachine state: the points of the submachine it uses (connection point references), by the names they have in the other file. On the machine: its own connection points.

**Transitions** (items of `transitions`, inside their source, in priority order): `type` (`"external"`, `"internal"` or `"local"`, required; a transition leaving an entry point is `"local"`), `trigger`, `guard`, `action`, `precondition`, `postcondition`, `target`. `target` is required, except for an internal transition, which has none.

**Texts:**

- `trigger`: the triggers, separated by `, ` (`"play, resume"`, `"after(5m)"`): event names; `after(<number><ms|s|m|h>)`, a time event (`after(0s)` is taken at once); or `all`, any event the state's other transitions don't name. One object per arrow. `defer`, the deferred events, is written the same way, with event names only.
- `entry`, `exit`, `do`, `action`: argument-less calls separated by `; ` (`"start(); log()"`).
- `guard`, `invariant`, `precondition`, `postcondition`: calls and state tests combined with `!`, `&&`, `||` and parentheses; `else` on the branches of a choice, junction, exit point or exit reference (their `guard`, or in a protocol machine their `precondition`). A state test `in(<state>)` names a state of the machine and holds while that state is active (`"in(Busy) && !isLate()"`).
- `submachine`: the path of the other `.fsm` file, relative to this one (one machine per file).
- `stereotype`, `context`: a name. `documentation` and a comment's `text`: free text, in any language.
- The names in these texts (events, calls, stereotypes, the context) are letters a-z or A-Z, digits and `_`, not starting with a digit: generated code uses them as they are.

A comment's **`anchors`** are what it is attached to: a list of references (texts: an element, a region, a point, an initial or history pseudostate, or the machine by its name), or, for a transition, `{ "source": <reference>, "trigger": <text>, "target": <reference> }` (`trigger` and `target` left out when the transition has none; an initial or history pseudostate's transition by its `source`). A comment without `anchors` is valid, and so is an anchor that matches nothing.

### Names and references

- Every element, region of `regions` and point has a name, never empty. A region written as its owner's fields has none.
- Names are unique in the file among the machine, every region and every element of every type. Point names are unique on their owner, and a point can't be named `initial`, `history` or `deepHistory`.
- A name can be in any language (`空闲`): generated code makes an identifier of it ([docs/CODEGEN.md](docs/CODEGEN.md)). It never contains spaces (ids and trace lines are space-separated words) or `.`, and contains `*` only as its last character. **A name ending with `*` is a generated name**, for an element that needs a name to be referenced but has none of its own (`choice1*`, `final1*`, `comment1*`, `region1*`, `entry1*`, …): generated code names such elements as it names unnamed ones.
- A **reference** (`target`, a comment's anchors) is the name of an element; `<owner>.<point>`, a point of a state or of the machine (the owner being the machine's name); or `<owner>.initial` / `<owner>.history` / `<owner>.deepHistory`, the owner being the region when it is named (an item of `regions`), else the state, or the machine's name at the top level. There are no paths: `A.B.C` is never a reference.
- Transitions, `initial`, `history` and `deepHistory` have no name. Where a transition must be found again (in a comment's anchor), it is found under its source by its `trigger` and `target`, then by order among identical ones.

### Formatting

- An object is written on one line (`{ "type": "external", "target": "Off" }`) when it holds no list and no object, else one field per line; the top-level object always one field per line. A list is written one item per line.
- Texts use JSON's minimal escapes (`\"`, `\\`, `\n`, `\t`, `\u00XX` for other control characters); other characters are written as they are.
- Writing is deterministic: reading a file written this way and writing it again gives the same bytes.

<details>
<summary>An example: <code>MediaPlayer.fsm</code> (<code>tests/cases/examples</code>)</summary>

```json
{
  "version": 1,
  "name": "MediaPlayer",
  "type": "behavioral",
  "documentation": "Example UML state machine: composite and orthogonal states, deep history, choice, exit point and an internal transition.",
  "initial": { "target": "Off" },
  "elements": [
    {
      "name": "comment1*",
      "type": "comment",
      "text": "Deep history restores the\nlast active playback substates\nafter a fault is reset.",
      "anchors": [
        "On.deepHistory"
      ]
    },
    {
      "name": "Off",
      "type": "state",
      "entry": "powerDown()",
      "transitions": [
        { "type": "external", "trigger": "powerOn", "target": "On" },
        { "type": "external", "trigger": "unplug", "target": "final1*" }
      ]
    },
    { "name": "final1*", "type": "final" },
    {
      "name": "On",
      "type": "state",
      "entry": "ampOn()",
      "exit": "ampOff()",
      "transitions": [
        { "type": "external", "trigger": "powerOff", "target": "Off" }
      ],
      "points": [
        {
          "name": "fault",
          "type": "exitPoint",
          "transitions": [
            { "type": "external", "target": "Fault" }
          ]
        }
      ],
      "initial": { "target": "Stopped" },
      "deepHistory": { "target": "Stopped" },
      "elements": [
        {
          "name": "Stopped",
          "type": "state",
          "entry": "rewind()",
          "transitions": [
            { "type": "external", "trigger": "play", "target": "Playing" },
            { "type": "external", "trigger": "eject", "target": "choice1*" }
          ]
        },
        {
          "name": "Paused",
          "type": "state",
          "do": "blinkLed()",
          "transitions": [
            { "type": "external", "trigger": "play", "target": "Playing" },
            { "type": "external", "trigger": "stop", "target": "Stopped" },
            { "type": "internal", "trigger": "volumeChanged", "action": "updateVolume()" },
            { "type": "external", "trigger": "after(5m)", "action": "saveBookmark()", "target": "Stopped" }
          ]
        },
        {
          "name": "choice1*",
          "type": "choice",
          "transitions": [
            { "type": "external", "guard": "else", "action": "openTray()", "target": "Stopped" },
            { "type": "external", "guard": "isTrayJammed()", "target": "On.fault" }
          ]
        },
        {
          "name": "Playing",
          "type": "state",
          "transitions": [
            { "type": "external", "trigger": "pause", "target": "Paused" }
          ],
          "regions": [
            {
              "name": "audio",
              "initial": { "target": "Stereo" },
              "elements": [
                {
                  "name": "Stereo",
                  "type": "state",
                  "transitions": [
                    { "type": "external", "trigger": "toggleAudio", "target": "Mono" }
                  ]
                },
                {
                  "name": "Mono",
                  "type": "state",
                  "transitions": [
                    { "type": "external", "trigger": "toggleAudio", "target": "Stereo" }
                  ]
                }
              ]
            },
            {
              "name": "video",
              "initial": { "target": "HD" },
              "elements": [
                {
                  "name": "HD",
                  "type": "state",
                  "transitions": [
                    { "type": "external", "trigger": "lowBandwidth", "target": "SD" }
                  ]
                },
                {
                  "name": "SD",
                  "type": "state",
                  "transitions": [
                    { "type": "external", "trigger": "highBandwidth", "target": "HD" }
                  ]
                }
              ]
            }
          ]
        }
      ]
    },
    {
      "name": "Fault",
      "type": "state",
      "entry": "showError()",
      "transitions": [
        { "type": "external", "trigger": "reset", "target": "On.deepHistory" }
      ]
    }
  ]
}
```

A submachine state, from `Order.fsm`, whose `Payment.fsm` declares the points `retry`, `failed` and `cancelled` in its top-level `points` (inside `Payment.fsm` they are referenced as `Payment.failed`):

```json
{
  "name": "Payment",
  "type": "state",
  "submachine": "Payment.fsm",
  "transitions": [
    { "type": "external", "target": "Shipped" }
  ],
  "points": [
    { "name": "retry", "type": "entryPoint" },
    {
      "name": "failed",
      "type": "exitPoint",
      "transitions": [
        { "type": "external", "target": "PaymentFailed" }
      ]
    },
    {
      "name": "cancelled",
      "type": "exitPoint",
      "transitions": [
        { "type": "external", "target": "Cart" }
      ]
    }
  ]
}
```

</details>

A protocol machine has `"type": "protocol"`, and its transitions carry `precondition` and `postcondition` instead of `guard` and `action`. A transition leaving a state is allowed when its precondition holds; a branch of a choice, junction, exit point or exit reference is selected by its precondition, as by a guard. Its states have no `entry`, `exit` or `do`, and it has no `history` or `deepHistory`.

### When files are broken

A reader never drops or guesses anything in the model: it either refuses the file, or reads it and keeps everything.

1. **Not valid JSON**: the file is refused, `fsm` generates nothing; the error is reported with its line.
2. **Valid JSON, wrong shape**: a missing `version`, `name` or `type`, an unknown value or field (`"gaurd"`), a value of the wrong kind, a `version` greater than 1 ("this version reads version 1 only"). The file is refused, nothing generated; each problem is reported with its line. Reading is strict: nothing is defaulted.
3. **The right shape, a wrong meaning**: a reference that names nothing, a name used twice, a point the submachine doesn't have, a bad name, an `initial` without `target`. The file is read, with validation errors; `fsm` generates nothing.

### Ids

The model has no ids, but they are derived from the names: they name elements in problems (`id` in the [library](#library)'s response) and in the code model, and so in generated code's traces.

| Element | Id |
| --- | --- |
| an element, a region of `regions` | its name |
| a point | `<state>.<point>`, or `<machine>.<point>` for the machine's own |
| an initial, history or deep history pseudostate | `<owner>.initial`, `<owner>.history`, `<owner>.deepHistory` (the owner as in references) |
| the unnamed region of a state, of the machine | `<state>.`, `<machine>.` |
| a transition | `<source>#<n>`, n counting the source's transitions from 1: `Paused#3`, `On.fault#1`, `MediaPlayer.initial#1` |

An id already taken (a name used twice, which is an error) gets `~2`, `~3`, … appended; an element without a name gets `~`.

### The old format

Before version 1 of the JSON format, a `.fsm` file was XMI 2.5.1. `fsm` refuses such files. What changed: names replace ids (a conversion gives unnamed elements generated names, a number to names used twice, and `_` for spaces in names); `effect` is now `action`; a submachine is a file path (no `#id`), and its points are referenced by name; the model hash is computed from the model's content, not the file's text, so reformatting a file doesn't change it.

## The .fsm.layout file format

A machine's drawing is a `<Name>.fsm.layout` file beside its `<Name>.fsm`, in JSON, formatted the same way. It is optional: `fsm write` doesn't read it, and `fsm check` reports its problems as warnings. Its JSON Schema is [`schemas/fsm-layout.schema.json`](schemas/fsm-layout.schema.json).

It mirrors the model file, with the same nesting, names and order:

| Object | Fields |
| --- | --- |
| top level | `version` (`1`, required, first; earlier files name it `format`), `points`, then the region fields or `regions` |
| region fields | `initial`, `history`, `deepHistory` (each `x`, `y`, `group`, and for its transition `bends`, `label`, `color`, `itemColors`), `elements` |
| item of `regions` | `name`, `size` (in a state: the region's extent along the state's region layout), then the region fields |
| element | `name`, `x`, `y`, `width`, `height`, `color`, `itemColors`, `group`, `regionLayout` (a state's: `"horizontal"` or `"vertical"`), `transitions`, `points`, then the region fields or `regions` |
| point | `name`, `x`, `y`, `color`, `itemColors`, `group`, `transitions` |
| transition, under its source | `trigger` and `target` (as in the model file: they identify it), `bends` (list of `{ "x", "y" }`), `label` (`{ "x", "y" }`, from the middle of the line), `color`, `itemColors` |

- `x` and `y` are the top-left corner, relative to the top-left corner of the owning state (the origin at the top level); a point's are relative to its state. Bend points are relative to the innermost state containing both ends of the transition (the state itself for a transition between a state and what it contains, or a self-transition; the origin at the top level). Numbers are rounded to 0.1.
- `width` and `height` are kept for states, comments, forks and joins; the other kinds have a fixed size. The default sizes: state 140 × 60, comment 160 × 64, fork and join 90 × 8, choice 28, junction 14, initial pseudostate and terminate 20, final state and history pseudostates 26, points 16.
- Colors are `#rrggbb`, lowercase. `itemColors` gives items their own colors, keyed by the model file's field names: `background` (a composite state's regions), `entry`, `exit`, `do`, `defer`, `invariant`, `trigger`, `guard`, `action`, `precondition`, `postcondition`. An initial or history pseudostate's color is its transition's.
- `group`: elements of a region sharing a group are one unit in the drawing (they move together).
- A transition's entry is found under its source by its trigger and target (the events it names, however the trigger is spaced; no `target` for an internal transition), then by order among identical ones. A transition needs no entry.

**Reading it.** A layout file that isn't valid JSON, or has the wrong shape, is left out entirely: every element is placed automatically. In a file of the right shape, an entry that matches nothing in the model (an element, point or region it doesn't have, a second entry for the same one, a transition its source doesn't have) is left out, with a warning. An element without an entry, or without `x` and `y`, is placed automatically, the same way on every read: its default size, at the right of the elements already placed in its region (40 apart, at the top of the highest), or at (30, 50) in an empty region of a state (80 lower for each region before it), (40, 40) at the top level; a state grows to hold what was placed in it (20 beyond it). Points without a place are on their state's border, entry points on its left side, exit points on its right, 24 apart from the top.

## Bundled templates

| Template | Writes, for a machine named `Order` |
| --- | --- |
| `ts` | TypeScript without dependencies: `OrderActions.ts` (events, states, the `OrderActions` interface to implement) and `Order.ts` (the `Order` class). |
| `sml` | C++17 for [Boost.SML](https://github.com/boost-ext/sml): `OrderEvents.h`, `OrderActions.h`, `Order.h`, `Order.cpp`, and `FsmTimers.h` shared by the machines with time events. |

Both implement UML run-to-completion semantics: an event queue, completion events, deferred events, timers through an injectable clock, do activities as start/stop hooks plus `activityDone()`, constraint checks reported to `onConstraintViolation`, one class per submachine, `onTerminate` for terminate pseudostates, and an `onTrace` hook reporting events, states entered and left, and transitions taken. [docs/CODEGEN.md](docs/CODEGEN.md) describes how to use the generated code and what the Boost.SML template works around.

## Writing a template

A template is a Jinja file, optionally starting with front matter between `---` lines:

```jinja
---
lang: cpp                   # preset for the guard and id filters: c, cpp, ts, java, python
guard:
  prefix: "actions_."       # overrides the preset: prefix, suffix, not, and, or, true, in
keywords: [signals, slots]  # more reserved words for the id filter
options:                    # free values, available as {{ options.namespace }}
  namespace: fsm
---
{% filter file(machine.name ~ "Actions.h") %}
#pragma once
namespace {{ options.namespace }} {
struct {{ machine.name }}Actions {
{% for a in actions %}
    virtual void {{ a | id }}() = 0;
{% endfor %}
{% for c in conditions %}
    virtual bool {{ c | id }}() = 0;
{% endfor %}
};
}
{% endfilter %}
```

The front matter is a small YAML subset: nested `key: value` maps, `- item` lists, inline `[a, b]` lists, quoted strings, numbers, booleans and `#` comments.

The template is rendered once per generated machine. Only the content of `file` blocks is written; text outside them is ignored. Machines may write the same file (a shared header) when they give it the same content. File names are relative to the output folder and may contain folders (`"include/" ~ machine.name ~ ".h"`), but not `..`.

Templates are data: they can't run code, and every filter is built in, so generating code from a repository never runs code from it.

### Variables

The [code model](docs/CODEGEN.md#code-model-reference) of the machine, one variable per field: `machine`, `states`, `regions`, `topRegions`, `events`, `timers`, `signals`, `actions`, `conditions`, `activities`, `transitions`, `submachines`, `entryPoints`, `exitPoints`, `start`, `invariants`, `features` and `tables`. Besides them, `options` (the front matter's `options`), `config` (the whole front matter) and `lang` (the language settings: `name`, `keywords`, `escape`, `guard`).

`generator` says what generated the files, for their first lines: `name` (`fsm`), `version` (fsm's, as `fsm --version` prints it), `template` (the template's file name, `sml.jinja`), `templateHash` (the hash of its text, line ends normalized) and `hash` (the hash of fsm's version and `templateHash`). `fsm write --check` compares `hash` as it compares the model hash: write it in every file, shared files included, so that files from another version of `fsm` or of the template are reported as out of date.

### Filters and functions

Besides Jinja's own (`join`, `map`, `selectattr`, `length`, `first`, `indent`, `lower`, `tojson`, ...):

| | Example | Result |
| --- | --- | --- |
| `file` | `{% filter file("a/B.h") %}…{% endfilter %}` | Writes the block's output to a file. |
| `guard` | `{{ t.guard \| guard }}`, `{{ c \| guard(prefix="self.") }}` | Condition tree in the template's language; `true` (the preset's) when there is none. A state test prints `in` with `{index}` (the state's index in `states`) and `{state}` (its name) replaced: `isIn({index})` by default (`self.is_in({index})` for `python`). |
| `id` | `{{ "delete" \| id }}` | Escapes reserved words: `delete_`. |
| `pascal`, `camel`, `snake`, `upper_snake` | `{{ "blinkLed" \| upper_snake }}` | `BLINK_LED`, also escaping reserved words. |
| `quote` | `{{ label \| quote }}` | A double-quoted string literal (C, C++, Java, TypeScript, Python). |
| `warn()` | `{% do warn("No forks: ", name, id=id) %}` | Reports a warning about the element with the id `id` (optional, see [Ids](#ids)), at its line in the `.fsm` file. Arguments are joined. |
| `error()` | `{% do error("Cannot generate ", name, id=id) %}` | Reports an error: every error is printed once the template has been rendered, and nothing is written. |

### Whitespace

Templates are rendered with `trim_blocks` and `lstrip_blocks`, the trailing newline kept, and no HTML escaping:

- A block tag (`{% for %}`, `{% if %}`, `{% endfor %}`, ...) alone on its line leaves no line, and so does a comment.
- A block tag at the end of a line also removes that line's newline: write `{{ ", " if not loop.first }}` rather than ending a line with `{% endif %}`, or use `+%}`.
- `{%-`, `-%}`, `{{-` and `-}}` remove the white space (newlines included) before or after the tag: `= { {{- list | join(", ") -}} };` prints `= {1, 2};`.
- Booleans print as `True` and `False`: write `{{ s.isFinal | lower }}` for `true`. Fields that may be null (`parent`, `submachine`, `guard`, ...) print as `None`: test them before printing.

Multi-line pieces, such as the steps of a transition, are macros called with `indent`, which indents every line but the first (the call's own indentation). An excerpt, printing three kinds of steps:

```jinja
{% macro steps(list) %}
{% for s in list %}
{% if s.kind == "call" %}
actions.{{ s.action | id }}();
{% elif s.kind == "enter" %}
enter({{ s.stateIndex }}); // {{ s.state }}
{% elif s.kind == "choice" %}
{% for b in s.branches %}
{{ "if" if loop.first else "} else if" }} ({{ b.guard | guard }}) {
  {{ steps(b.steps) | indent(2) }}
{% endfor %}
}
{% endif %}
{% endfor %}
{% endmacro %}

void fire(int t) {
    switch (t) {
{% for t in transitions %}
    case {{ t.index }}:
{% if t.steps %}
        {{ steps(t.steps) | indent(8) }}
{% endif %}
        break;
{% endfor %}
    }
}
```

Test the list before such a call when it may be empty, or the call's indentation is left as a line of spaces. `templates/ts.jinja` is a complete example to copy: it handles every step kind and has the small runtime the steps rely on.

## Library

The library (`src/lib.rs`, crate `fsm_cli`) is the pipeline of `fsm write` without a file system: `fsm_cli::run_json(request)` takes a JSON request and gives a JSON response (UTF-8 bytes), `fsm_cli::run` the same as Rust values. It reads no files and doesn't touch the process, so a program built for WebAssembly can use it too.

The request holds what `fsm write` would read: every `.fsm` file the generation may need (the files to generate and the machines their submachine states use, found through the states' `submachine` paths, relative to the folder of the file holding them), and the template's text. Paths are `/`-separated; relative ones are resolved against `cwd`, and messages show paths relative to it.

```jsonc
{
  "cwd": "/work",                          // optional, "/" by default
  "files": { "/work/Order.fsm": "{\n  \"version\": 1, …", "/work/sub/Payment.fsm": "{ …" },  // path → text
  "generate": ["Order.fsm"],               // the files to generate, in order
  "template": "---\nlang: ts\n---\n…",     // the template's text
  "templateName": "ts.jinja"               // its name in messages
}
```

The response holds what `fsm write` would write and print:

```jsonc
{
  "exitCode": 0,                           // fsm write's: 0, 1 errors in the machines or the template, 2 bad request
  "files": [                               // the files to write (none unless exitCode is 0)
    { "path": "Order.ts", "content": "…", "source": "Order.fsm", "modelHash": "3f1c…", "generatorHash": "9d0b…" }
  ],
  "issues": [                              // its stderr lines: file:line: severity: message
    { "file": "Order.fsm", "line": 12, "id": "Cart#1", "severity": "warning", "message": "…" }
  ],
  "error": null                            // or its last line, without "fsm: "
}
```

A file missing from `files` is reported as `fsm write` reports a file that can't be read. `modelHash` and `generatorHash` (the template's `generator.hash`) are what `--check` looks for in a generated file. An issue's `id`, which was the element's xmi:id in the old format, is now the element's [id](#ids), derived from the names (`Off`, `On.fault`, `Cart#1`): the one the code model and generated code's traces use. It is empty for the machine itself and for a problem of the file's text or shape, which `line` places.

## Coming from the Handlebars templates

Templates used to be Handlebars (`.hbs`). They no longer are: `fsm` reads Jinja templates only, and refuses a `.hbs` one. To convert a template, start from the bundled `ts.jinja` or `sml.jinja`, which were converted from `ts.hbs` and `sml.hbs` and generate the same files, and translate what you changed with this table:

| Handlebars | Jinja |
| --- | --- |
| `{{#file (concat machine.name ".h")}}…{{/file}}` | `{% filter file(machine.name ~ ".h") %}…{% endfilter %}` |
| `{{guard guard prefix="self."}}`, `{{id name}}`, `{{pascal name}}` | `{{ guard \| guard(prefix="self.") }}`, `{{ name \| id }}`, `{{ name \| pascal }}` |
| `{{upper name}}` | `{{ name \| upper_snake }}` (Jinja's `upper` only changes the case) |
| `{{join states ", " "index"}}` | `{{ states \| map(attribute="index") \| join(", ") }}` |
| `{{quote label}}` | `{{ label \| quote }}` |
| `(includes list x)`, `(eq a b)`, `(and a b)`, `(not a)` | `x in list`, `a == b`, `a and b`, `not a` |
| `{{#switch kind}}{{#case "a" "b"}}…{{/case}}{{#default}}…{{/default}}{{/switch}}` | `{% if kind in ["a", "b"] %}…{% else %}…{% endif %}` |
| `{{warn "x" id=id}}`, `{{error "x" id=id}}` | `{% do warn("x", id=id) %}`, `{% do error("x", id=id) %}` |
| `{{#each list}}{{#unless @first}}, {{/unless}}…{{/each}}`, `@index`, `@last` | `{% for x in list %}{{ ", " if not loop.first }}…{% endfor %}`, `loop.index0`, `loop.last` |
| `{{../name}}`, `@root.machine` | name the loop variables (`{% for s in states %}`); top-level variables are visible everywhere |
| `{{#*inline "steps"}}…{{/inline}}` and `{{> steps}}` | `{% macro steps(list) %}…{% endmacro %}` and `{{ steps(list) \| indent(n) }}` |
| `{{lookup map key}}` | `map[key]` |
| `{{list.length}}` | `list \| length`, or `list` alone in a test |
