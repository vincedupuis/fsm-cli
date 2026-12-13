// The behaviour tests' TypeScript runtime (tests/behaviour.rs): the script, the log, the conditions and fake timers.
// The same as harness.h, so that both print the same lines for the same machine and script.

/** A line of a script: `op arg value`, as written (`text`). */
export interface Command {
  op: string;
  arg: string;
  value: string;
  text: string;
}

/** The script's commands: one per line, without empty lines and `#` comments. */
export function parseScript(text: string): Command[] {
  const script: Command[] = [];
  for (const raw of text.split('\n')) {
    const line = raw.endsWith('\r') ? raw.slice(0, -1) : raw;
    if (line === '' || line.startsWith('#')) continue;
    const [op = '', arg = '', value = ''] = line.split(/\s+/);
    script.push({ op, arg, value, text: line });
  }
  return script;
}

/** The lines one command may print: past them, the machine is stuck in a run-to-completion step that never ends. */
const STEP_LIMIT = 20000;

/** Thrown when the machine is stuck in a step: the run ends. */
export class Stuck extends Error {}

interface Pending {
  due: number;
  id: number;
  fire: () => void;
}

export class Harness {
  readonly conditions = new Map<string, boolean>();
  /**
   * The events an action sends to the machine when it is called (`sends <action> <event>`), and the actions whose
   * calls print the active states (`watch <action>`): an action is named as the script names it, a submachine's by
   * the submachine states leading to it (`Job.begin`).
   */
  readonly sends = new Map<string, string[]>();
  readonly watched: string[] = [];
  /** Sends an event to the machine; the machine's active states, as the line printed after each command. */
  send: (event: string) => void = () => {};
  active: () => string = () => '';
  readonly lines: string[] = [];
  private now = 0;
  private next = 1;
  private pending: Pending[] = [];

  /** Timers on a fake clock that only advance() moves: the due timers fire in the order they are due, then started. */
  readonly clock = {
    setTimeout: (fire: () => void, ms: number): unknown => {
      const id = this.next++;
      this.pending.push({ due: this.now + Math.ceil(ms), id, fire });
      return id;
    },
    clearTimeout: (handle: unknown): void => {
      this.pending = this.pending.filter((p) => p.id !== handle);
    },
  };

  /** Lines printed since the last command (`> ...`). */
  private printed = 0;

  /** Prints a line. Past STEP_LIMIT lines for one command, the machine is stuck in a step: `stuck`, and the run ends. */
  log(line: string): void {
    this.printed = line.startsWith('> ') ? 0 : this.printed + 1;
    this.lines.push(line);
    if (this.printed > STEP_LIMIT) {
      this.lines.push('stuck');
      throw new Stuck();
    }
  }

  /** A condition is false until a script sets it; each evaluation is printed. */
  condition(prefix: string, name: string): boolean {
    const value = this.conditions.get(name) ?? false;
    this.log(`check ${prefix} ${name} ${value}`);
    return value;
  }

  /** The action `action` of the machine `prefix` (`Outer.Job`) was called. */
  called(prefix: string, action: string): void {
    const dot = prefix.indexOf('.');
    const name = (dot < 0 ? '' : prefix.slice(dot + 1) + '.') + action;
    if (this.watched.includes(name)) this.log(`watch ${name} ${this.active()}`);
    for (const event of this.sends.get(name) ?? []) this.send(event);
  }

  /** The delays left of the pending timers, in the order they fire: ` 1000 300000`. */
  delays(): string {
    const list = [...this.pending].sort((a, b) => a.due - b.due || a.id - b.id);
    return list.map((p) => ` ${p.due - this.now}`).join('');
  }

  advance(ms: number): void {
    const until = this.now + ms;
    for (;;) {
      let first: Pending | undefined;
      for (const p of this.pending) {
        if (p.due <= until && (!first || p.due < first.due || (p.due === first.due && p.id < first.id))) first = p;
      }
      if (!first) break;
      this.now = first.due;
      const fire = first.fire;
      this.pending = this.pending.filter((p) => p !== first);
      fire();
    }
    this.now = until;
  }
}
