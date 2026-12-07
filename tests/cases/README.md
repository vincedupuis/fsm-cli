# Test cases of the .fsm format

New-format machines, some with their layout file (`<Name>.fsm.layout`), with the problems `fsm check` reports for them (`expected.json` in each folder: by file, each problem's line, element id, severity and message, in `fsm check`'s order). Each folder is read as `fsm check` would read it, submachines resolved within it.

- `examples/`: example machines.
- `rules/`: every validation rule that a file can break.
- `submachines/`: submachine states, their points, missing and broken machine files.
- `shape/`: text that isn't JSON, and every kind of shape error.
- `layout/`: layout files: their shape errors, and entries that match nothing in the model (warnings).

`expected.json` is written by `fsm`: `FSM_UPDATE_CASES=1 cargo test --test cases`. Other readers of the format can check themselves against these files: the release attaches them as `fsm-cases-<version>.tar.gz`.
