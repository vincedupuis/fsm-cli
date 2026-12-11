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

interface Pending {
  due: number;
  id: number;
  fire: () => void;
}

export class Harness {
  readonly conditions = new Map<string, boolean>();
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

  log(line: string): void {
    this.lines.push(line);
  }

  /** A condition is false until a script sets it. */
  condition(name: string): boolean {
    return this.conditions.get(name) ?? false;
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
