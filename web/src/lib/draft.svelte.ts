/** What someone has changed and not applied yet. The server says what is wrong
 * in it, and writes the files. */
import type { Checked, Config } from "./config";
import type { Doc } from "./doc";
import type { Link } from "./link.svelte";

/** A check follows the last change after this long. */
const PAUSE = 300;
const STEPS = 50;

type File = keyof Doc;
type Applied = Partial<Checked> & { failed?: string };

/** The same text for the same content, whatever the order of the keys. */
const text = (content: unknown): string =>
  JSON.stringify(content, (_, value) =>
    value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => (a < b ? -1 : 1)))
      : value,
  );
export const isSame = (a: unknown, b: unknown) => text(a) === text(b);

const filesOf = (...docs: Doc[]) => [
  ...new Set(docs.flatMap((doc) => Object.keys(doc) as File[])),
];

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
  /** For a new patch, the one that it was made from: it keeps its comments. */
  #like: Record<string, string> = {};
  #link: Link;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #turn = 0;
  #gesture = "";

  /** With the patches that are new, and those that are gone. */
  changed = $derived(
    filesOf(this.doc, this.#from).filter((file) => !isSame(this.doc[file], this.#from[file])),
  );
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
    const now: Doc = config.files;
    const files = filesOf(now, this.doc, this.#from);
    /** The files that stay as they are in the draft. */
    const mine = new Set<File>();
    let isLost = false;
    // What was undone would bring back the files of before.
    const isOther = (file: File) => !isSame(this.doc[file], now[file]);
    if (files.some((file) => isOther(file) && !isSame(this.#from[file], now[file]))) this.past = [];
    for (const file of this.changed) {
      if (!isOther(file)) continue;
      mine.add(file);
      if (!isSame(this.#from[file], now[file])) isLost = true;
    }
    const mix = (doc: Doc) => {
      const parts = files.map((file) => [file, (mine.has(file) ? doc : now)[file]]);
      return Object.fromEntries(parts.filter(([, content]) => content !== undefined)) as Doc;
    };
    [this.doc, this.#from] = [mix(this.doc), mix(this.#from)];
    this.#outdated = isLost;
    this.#check();
  }

  /** `make` changes the copy that it is given. All that belongs to one `gesture`,
   * such as moving a slider, is undone at once. */
  change(make: (doc: Doc) => void, gesture = "") {
    const goesOn = gesture !== "" && gesture === this.#gesture;
    this.#gesture = gesture;
    const doc = structuredClone(this.doc);
    make(doc);
    if (text(doc) === text(this.doc)) return;
    if (!goesOn) this.past = [...this.past.slice(1 - STEPS), this.doc];
    this.#set(doc);
  }

  /** Says which patch a new one is made from, or `null`. */
  copied(from: File | null, to: File) {
    if (from === null) delete this.#like[to];
    else this.#like[to] = this.#from[from] ? from : (this.#like[from] ?? from);
  }

  undo() {
    const last = this.past.at(-1);
    this.#gesture = "";
    if (!last) return;
    this.past = this.past.slice(0, -1);
    this.#set(last);
  }

  /** Forgets it, and takes the files as they are. */
  restart() {
    if (!this.#link.config) return;
    this.past = [];
    this.failed = "";
    this.#from = this.doc = this.#link.config.files;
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
    // `null` for a file that is not there.
    const only = (doc: Doc) => Object.fromEntries(files.map((file) => [file, doc[file] ?? null]));
    const like = Object.fromEntries(files.flatMap((file) => {
      const other = this.#like[file];
      return other ? [[file, other]] : [];
    }));
    try {
      const body = JSON.stringify({ from: only(this.#from), files: only(this.doc), like });
      const answer = await fetch(`/api/${call}`, { method: "POST", body });
      return await answer.json();
    } catch {
      // The page says that it is no longer connected.
      return null;
    }
  }
}
