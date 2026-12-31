/** What someone has changed and not applied yet. The server says what is wrong
 * in it, and writes the files. */
import type { Checked, Config } from "./config";
import type { Doc } from "./doc";
import type { Link } from "./link.svelte";

/** A check follows the last change after this long. */
const PAUSE = 300;
const STEPS = 50;
const FILES = ["hardware.toml", "setup.toml"] as const;

type File = (typeof FILES)[number];
type Applied = Partial<Checked> & { failed?: string };

/** The same text for the same content, whatever the order of the keys. */
const text = (content: unknown): string =>
  JSON.stringify(content, (_, value) =>
    value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => (a < b ? -1 : 1)))
      : value,
  );
export const isSame = (a: unknown, b: unknown) => text(a) === text(b);

const docOf = ({ files }: Config): Doc => ({
  "hardware.toml": files["hardware.toml"],
  "setup.toml": files["setup.toml"],
});

export class Draft {
  /** Never changed in place. */
  doc = $state.raw<Doc>({ "hardware.toml": {}, "setup.toml": {} });
  past = $state.raw<Doc[]>([]);
  /** What the server says of it. `null` until it has answered. */
  checked = $state.raw<Checked | null>(null);
  applying = $state(false);
  /** Why it could not be written. */
  failed = $state("");
  /** The files as they were when it was begun. */
  #from = $state.raw<Doc>(this.doc);
  #outdated = $state(false);
  #link: Link;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #turn = 0;

  changed = $derived(FILES.filter((file) => !isSame(this.doc[file], this.#from[file])));
  /** Whether someone else has changed the same files. */
  outdated = $derived(this.#outdated || (this.checked?.outdated.length ?? 0) > 0);
  errors = $derived(
    this.changed.length && this.checked && "errors" in this.checked.config
      ? this.checked.config.errors
      : [],
  );
  ready = $derived(
    this.changed.length > 0 &&
      this.checked !== null &&
      !this.errors.length &&
      !this.outdated &&
      !this.applying,
  );

  constructor(link: Link) {
    this.#link = link;
  }

  /** The files are now these ones. */
  follow(config: Config) {
    const now = docOf(config);
    const next = { doc: { ...this.doc }, from: { ...this.#from } };
    const take = <F extends File>(file: F) => {
      next.doc[file] = now[file];
      next.from[file] = now[file];
    };
    let isLost = false;
    // What was undone would bring back the files of before.
    const isOther = (file: File) => !isSame(this.doc[file], now[file]);
    if (FILES.some((file) => isOther(file) && !isSame(this.#from[file], now[file]))) this.past = [];
    for (const file of FILES) {
      const isMine = this.changed.includes(file);
      if (!isMine || isSame(this.doc[file], now[file])) take(file);
      else if (!isSame(this.#from[file], now[file])) isLost = true;
    }
    this.doc = next.doc;
    this.#from = next.from;
    this.#outdated = isLost;
    this.#check();
  }

  /** `make` changes the copy that it is given. */
  change(make: (doc: Doc) => void) {
    const doc = structuredClone(this.doc);
    make(doc);
    if (text(doc) === text(this.doc)) return;
    this.past = [...this.past.slice(1 - STEPS), this.doc];
    this.#set(doc);
  }

  undo() {
    const last = this.past.at(-1);
    if (!last) return;
    this.past = this.past.slice(0, -1);
    this.#set(last);
  }

  /** Forgets it, and takes the files as they are. */
  restart() {
    if (!this.#link.config) return;
    this.past = [];
    this.failed = "";
    this.#from = this.doc = docOf(this.#link.config);
    this.#outdated = false;
    this.#check();
  }

  async apply() {
    if (!this.ready) return;
    this.applying = true;
    this.failed = "";
    const answer = await this.#ask("apply");
    this.applying = false;
    if (!answer) return;
    if (answer.failed) this.failed = answer.failed;
    else if (answer.outdated?.length) this.#outdated = true;
    else if (answer.config) this.#link.receive({ config: answer.config });
  }

  #set(doc: Doc) {
    this.doc = doc;
    this.failed = "";
    this.#check();
  }

  #check() {
    clearTimeout(this.#timer);
    const turn = ++this.#turn;
    this.checked = null;
    if (!this.changed.length) return;
    this.#timer = setTimeout(async () => {
      const answer = await this.#ask("check");
      if (turn !== this.#turn || !answer) return;
      if (answer.failed) this.failed = answer.failed;
      else this.checked = answer as Checked;
    }, PAUSE);
  }

  /** The text of a file, as it would be written. */
  async written(file: File): Promise<string> {
    const answer = await this.#ask("check", [file]);
    return answer?.texts?.[file] ?? "";
  }

  async #ask(call: "check" | "apply", files: File[] = this.changed): Promise<Applied | null> {
    const only = (doc: Doc) => Object.fromEntries(files.map((file) => [file, doc[file]]));
    try {
      const body = JSON.stringify({ from: only(this.#from), files: only(this.doc) });
      const answer = await fetch(`/api/${call}`, { method: "POST", body });
      return await answer.json();
    } catch {
      // The page says that it is no longer connected.
      return null;
    }
  }
}
