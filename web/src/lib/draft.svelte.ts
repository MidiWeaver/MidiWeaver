/** What someone has changed and not applied yet. The server says what is wrong
 * in it, and writes the files. */
import type { Checked, Config, Problem } from "./config";
import type { Doc } from "./doc";
import type { Link } from "./link.svelte";
import { isSame, text } from "./same";

/** A check follows the last change after this long. */
const PAUSE = 300;
/** What is typed without stopping longer than this is undone at once. */
const REST = 1000;
const STEPS = 50;

export type File = keyof Doc;
type Applied = Partial<Checked> & { failed?: string };

/** A file whose text is changed by hand. */
export interface Hand {
  text: string;
  /** Its text when that began, or `null` for a new file. */
  read: string | null;
  /** What `text` says, once the server has read it. What the draft says more is
   * put into it. */
  doc: Doc[File] | null;
}
type Hands = Partial<Record<File, Hand>>;

export interface Step {
  doc: Doc;
  hands: Hands;
}

const filesOf = (...docs: object[]) => [
  ...new Set(docs.flatMap((doc) => Object.keys(doc) as File[])),
];

export class Draft {
  /** Never changed in place. */
  doc = $state.raw<Doc>({ "hardware.toml": {}, "setup.toml": {} });
  hands = $state.raw<Hands>({});
  past = $state.raw<Step[]>([]);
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
  /** The one that it was made from in the draft, whose text it takes. */
  #near: Partial<Record<File, File>> = {};
  #link: Link;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #turn = 0;
  #gesture = "";
  #typed = 0;
  /** What is wrong in a text that nothing uses. */
  #unused = $state.raw<Problem[]>([]);

  /** With the patches that are new, and those that are gone. */
  changed = $derived(
    filesOf(this.doc, this.#from, this.hands).filter(
      (file) => this.hands[file] !== undefined || !isSame(this.doc[file], this.#from[file]),
    ),
  );
  /** The texts that the server has not read, or cannot: the draft does not say
   * what is in them. */
  unread = $derived(this.changed.filter((file) => this.hands[file]?.doc === null));
  /** Whether someone else has changed the same files. */
  outdated = $derived(this.#outdated || (this.checked?.outdated.length ?? 0) > 0);
  errors = $derived(
    this.changed.length && this.checked && "errors" in this.checked.config
      ? this.checked.config.errors
      : this.#unused,
  );
  ready = $derived(
    this.changed.length > 0 &&
      this.checked !== null &&
      !this.errors.length &&
      !this.unread.length &&
      !this.outdated &&
      !this.applying,
  );

  constructor(link: Link) {
    this.#link = link;
  }

  /** The files are now these ones. */
  follow(config: Config) {
    // The answer says more.
    if (this.applying) return;
    const now: Doc = config.files;
    const files = filesOf(now, this.doc, this.#from);
    /** The files that stay as they are in the draft. */
    const mine = new Set<File>();
    let isLost = false;
    // What was undone would bring back the files of before.
    const isOther = (file: File) => !isSame(this.doc[file], now[file]);
    if (files.some((file) => isOther(file) && !isSame(this.#from[file], now[file]))) this.past = [];
    for (const file of this.changed) {
      // The server compares the texts themselves.
      if (this.hands[file] || !isOther(file)) continue;
      mine.add(file);
      if (!isSame(this.#from[file], now[file])) isLost = true;
    }
    const mix = (doc: Doc, isMine: (file: File) => boolean) => {
      const parts = files.map((file) => [file, (isMine(file) ? doc : now)[file]]);
      return Object.fromEntries(parts.filter(([, content]) => content !== undefined)) as Doc;
    };
    const from = mix(this.#from, (file) => mine.has(file));
    this.doc = mix(this.doc, (file) => mine.has(file) || this.hands[file] !== undefined);
    this.#from = from;
    this.#outdated = isLost;
    this.#check();
  }

  /** `make` changes the copy that it is given. All that belongs to one `gesture`,
   * such as moving a slider, is undone at once. */
  change(make: (doc: Doc) => void, gesture = "") {
    // It would be made on something else than what is written.
    if (this.unread.length) return;
    const goesOn = gesture !== "" && gesture === this.#gesture;
    this.#gesture = gesture;
    const doc = structuredClone(this.doc);
    make(doc);
    if (text(doc) === text(this.doc)) return;
    const hands: Hands = {};
    for (const file of filesOf(doc)) {
      const hand = this.hands[file];
      const near = this.doc[file] ? undefined : this.#near[file];
      const other = near && this.hands[near];
      if (hand) hands[file] = hand;
      else if (other) hands[file] = { ...other, read: null };
    }
    this.#set({ doc, hands }, goesOn);
  }

  /** Changes the text of a file. `read` is the one that it has. */
  write(file: File, text: string, read: string | null) {
    const gesture = `text ${file}`;
    const goesOn = gesture === this.#gesture && Date.now() - this.#typed < REST;
    this.#gesture = gesture;
    this.#typed = Date.now();
    const hands = { ...this.hands };
    let { doc } = this;
    const begun = hands[file]?.read ?? read;
    if (text === begun) {
      delete hands[file];
      doc = { ...doc, [file]: this.#from[file] };
      if (!doc[file]) delete doc[file];
    } else {
      hands[file] = { text, read: begun, doc: null };
    }
    this.#set({ doc, hands }, goesOn);
  }

  /** The text of a file, if it is the one that someone has written. */
  typed(file: File): string | null {
    const hand = this.hands[file];
    return hand && (!hand.doc || isSame(hand.doc, this.doc[file])) ? hand.text : null;
  }

  /** Whether the draft deletes it. */
  isRemoved = (file: File) => this.#from[file] !== undefined && !this.doc[file] && !this.hands[file];

  /** Says which patch a new one is made from, or `null`. */
  copied(from: File | null, to: File) {
    if (from === null) delete this.#like[to];
    else this.#like[to] = this.#from[from] ? from : (this.#like[from] ?? from);
    if (from === null) delete this.#near[to];
    else this.#near[to] = from;
  }

  undo() {
    const last = this.past.at(-1);
    this.#gesture = "";
    if (!last) return;
    this.past = this.past.slice(0, -1);
    this.#set(last, true);
  }

  /** Forgets it, and takes the files as they are. */
  restart() {
    this.past = [];
    this.failed = "";
    this.hands = {};
    this.#from = this.doc = this.#link.config?.files ?? this.#from;
    this.#outdated = false;
    this.#check();
  }

  async apply() {
    if (!this.ready) return;
    this.applying = true;
    this.failed = "";
    const texts = Object.fromEntries(
      this.changed.flatMap((file) => {
        const typed = this.typed(file);
        return typed === null ? [] : [[file, typed]];
      }),
    );
    const answer = await this.#ask("apply");
    this.applying = false;
    if (answer?.config) {
      this.hands = {};
      this.#link.texts = { ...this.#link.texts, ...texts };
      // These texts began with a file that is no longer there.
      if (this.past.some(({ hands }) => Object.keys(hands).length)) this.past = [];
      this.#link.receive({ config: answer.config });
      return;
    }
    if (answer?.failed) this.failed = answer.failed;
    else if (answer?.outdated?.length) this.#outdated = true;
    // What came in the meantime.
    const { config } = this.#link;
    if (config && !isSame(config.files, this.#from)) this.follow(config);
  }

  #set({ doc, hands }: Step, goesOn: boolean) {
    if (!goesOn) this.past = [...this.past.slice(1 - STEPS), { doc: this.doc, hands: this.hands }];
    this.doc = doc;
    this.hands = hands;
    this.failed = "";
    this.#check();
  }

  #check() {
    clearTimeout(this.#timer);
    const turn = ++this.#turn;
    this.checked = null;
    this.#unused = [];
    if (!this.changed.length) return;
    this.#timer = setTimeout(async () => {
      const answer = await this.#ask("check");
      if (turn !== this.#turn || !answer) return;
      if (answer.failed) this.failed = answer.failed;
      else {
        this.#read(answer as Checked);
        this.checked = answer as Checked;
      }
    }, PAUSE);
  }

  /** Takes what the texts say, now that the server has read them. */
  #read({ config }: Checked) {
    if ("errors" in config) return;
    const [doc, hands] = [{ ...this.doc }, { ...this.hands }];
    const { unread } = this;
    for (const file of unread) {
      const hand = hands[file];
      const says = config.files[file];
      if (!hand || !says) continue;
      Object.assign(doc, { [file]: says });
      hands[file] = { ...hand, doc: says };
    }
    this.hands = hands;
    this.doc = doc;
    // Nothing uses those that are still not read: the rest is right.
    const isWrong = (file: string) => (this.unread as string[]).includes(file);
    this.#unused = config.warnings.filter(({ file }) => isWrong(file));
  }

  /** The text of a file, as it would be written. */
  async written(file: File): Promise<string> {
    const typed = this.typed(file);
    if (typed !== null) return typed;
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
    const hands = files.flatMap((file) => {
      const hand = this.hands[file];
      return hand ? [{ file, ...hand }] : [];
    });
    const changes = only(this.doc);
    // The text says it all.
    for (const { file } of hands) if (this.typed(file) !== null) delete changes[file];
    const texts = Object.fromEntries(hands.map(({ file, text }) => [file, text]));
    const read = Object.fromEntries(hands.map(({ file, read }) => [file, read]));
    try {
      const body = JSON.stringify({ from: only(this.#from), files: changes, like, texts, read });
      const answer = await fetch(`/api/${call}`, { method: "POST", body });
      return await answer.json();
    } catch {
      // The page says that it is no longer connected.
      return null;
    }
  }
}
