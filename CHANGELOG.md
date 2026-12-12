# Changelog

What changed in each version of `fsm`, from 0.18.0 on, and its known issues. A change of the generated files, the
messages or the exit codes is a change of behavior, listed first. Versions before 0.18.0: the notes of their
[GitHub Releases](https://github.com/vincedupuis/fsm-cli/releases).

## Unreleased

### Changes of behavior

- **`ts`: `stop()` does nothing once the machine has terminated.** It left the states still active, running their exit
  behaviors and stopping their do activities a second time, which a terminate pseudostate rules out; the `sml`
  template's `stopMachine()` already did nothing.
