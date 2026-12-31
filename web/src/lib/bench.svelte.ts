/** What someone is doing in the page of the patches, and what the patch gives
 * when it is tried. */
import type { PatchFile, Shown } from "./config";
import type { Desk } from "./desk.svelte";
import { Ears } from "./ears.svelte";
import { type Doc, pathOf } from "./doc";
import { knobsOf, linesOf, makesNotes, playable, plugKind, plugSize } from "./patch";
import {
  type PlugSide,
  dropPatch,
  followPatch,
  freePatch,
  renamePatch,
  routesUsing,
  settle,
} from "./patch-edit";

/** What the panel shows. */
export type Picked =
  | { what: "node" | "gap"; line: number; place: number }
  | { what: "end"; line: number }
  | { what: "plug"; side: PlugSide; name: string }
  | { what: "param"; name: string }
  | { what: "line" };

/** A try follows the last change after this long. */
const PAUSE = 150;

export const hashOf = (patch: string | null) => (patch === null ? "#patches" : `#patches/${encodeURIComponent(patch)}`);

export class Bench {
  desk: Desk;
  ears = new Ears();
  /** Holds a note, for a patch that receives none. */
  #hold = $state<boolean | null>(null);
  /** The patch that is open. */
  name = $state<string | null>(null);
  #picked = $state.raw<Picked | null>(null);
  /** The keys that are held, and where the controls are, in the trial. */
  keys = $state.raw<readonly number[]>([]);
  turned = $state.raw<Record<string, number>>({});
  /** The input that the keys play. */
  #into = $state<string | null>(null);

  file = $derived.by((): PatchFile | null =>
    this.name === null ? null : (this.desk.draft.doc[pathOf(this.name)] ?? null),
  );
  lines = $derived.by(() => (this.file ? linesOf(this.file) : []));
  played = $derived.by(() => (this.file ? playable(this.file) : null));
  tempo = $derived.by(() => {
    const tempo = this.desk.draft.doc["setup.toml"].clock?.tempo;
    return (typeof tempo === "object" ? tempo.default : tempo) ?? null;
  });
  /** What can be played with the keys. */
  keyed = $derived.by(() => this.#inputs(true));
  into = $derived.by(() => this.keyed.find((name) => name === this.#into) ?? this.keyed[0]);
  /** What can be moved: inputs, then parameters (`$name`). */
  knobs = $derived.by(() => [
    ...this.#inputs(false),
    ...(this.file ? knobsOf(this.file).map((name) => `$${name}`) : []),
  ]);

  constructor(desk: Desk) {
    this.desk = desk;
    desk.link.hear = (played) => {
      // The lines that are not finished have an output of their own.
      const isOwn = (output: string) => this.file?.outputs?.[output] !== undefined;
      this.ears.hear(played.filter(([, output]) => output === null || isOwn(output)));
    };
  }

  get hold(): boolean {
    if (this.keyed.length) return false;
    return this.#hold ?? !(this.file && makesNotes(this.file));
  }

  set hold(hold: boolean) {
    this.#hold = hold;
  }

  #inputs = (areKeys: boolean) =>
    Object.entries(this.file?.inputs ?? {})
      .filter(([, plug]) => (plugKind(plug) === "midi") === areKeys)
      .map(([name]) => name);

  /** `null` once it is no longer there. */
  get picked(): Picked | null {
    const [picked, file] = [this.#picked, this.file];
    if (!picked || !file) return null;
    switch (picked.what) {
      case "line":
        return picked;
      case "plug":
        return file[picked.side]?.[picked.name] ? picked : null;
      case "param":
        return file.params?.[picked.name] ? picked : null;
      default: {
        const flow = file.flows?.[picked.line];
        const count = flow?.through?.length ?? 0;
        if (!flow || (picked.what === "node" && picked.place >= count)) return null;
        return picked.what === "gap" && picked.place > count ? null : picked;
      }
    }
  }

  pick(picked: Picked | null) {
    this.#picked = picked;
  }

  open(name: string | null) {
    if (name === this.name) return;
    this.name = name;
    this.#picked = null;
    this.keys = [];
    this.turned = {};
    this.#hold = null;
  }

  /** Changes the patch. `make` can return what the panel then shows. */
  edit(make: (file: PatchFile, doc: Doc) => Picked | null | void, gesture?: string) {
    const { name } = this;
    if (name === null) return;
    let next: Picked | null | void = undefined;
    this.desk.draft.change((doc) => {
      const file = doc[pathOf(name)];
      if (!file) return;
      const before = structuredClone(file);
      next = make(file, doc);
      settle(file);
      followPatch(doc, name, before);
    }, gesture);
    if (next !== undefined) this.#picked = next ?? null;
  }

  /** Adds a patch, a copy of another one or not, and opens it. */
  create(file: PatchFile, from: string | null, picked: Picked | null = null) {
    const { config } = this.desk.link;
    if (!config) return;
    const { draft } = this.desk;
    const name = freePatch(draft.doc, from ?? "patch", config);
    draft.copied(from === null ? null : pathOf(from), pathOf(name));
    draft.change((doc) => {
      doc[pathOf(name)] = structuredClone(file);
    });
    this.go(name, true);
    this.#picked = picked;
  }

  rename(to: string) {
    const from = this.name;
    if (from === null || to === from) return;
    const { draft } = this.desk;
    draft.copied(pathOf(from), pathOf(to));
    draft.change((doc) => renamePatch(doc, from, to));
    const picked = this.#picked;
    this.go(to);
    this.#picked = picked;
  }

  /** The address follows. `isNew` to come back with the browser. */
  go(name: string | null, isNew = false) {
    this.open(name);
    if (isNew) history.pushState(null, "", hashOf(name));
    else history.replaceState(null, "", hashOf(name));
  }

  drop() {
    const { name } = this;
    if (name === null) return;
    this.desk.draft.change((doc) => dropPatch(doc, name));
    this.go(null);
  }

  /** The scenes that use a patch, `null` for all of them, once for each route. */
  usedIn = (patch: string) =>
    routesUsing(this.desk.draft.doc, patch).map(({ scene }) => scene);

  /** Where a control of the trial is. */
  at(name: string): number {
    const turned = this.turned[name];
    if (turned !== undefined) return turned;
    if (name.startsWith("$")) return Number(this.file?.params?.[name.slice(1)]?.default ?? 0);
    const plug = this.file?.inputs?.[name];
    return plug && plugKind(plug) === "unipolar" ? 0.5 : 0;
  }

  /** How far it goes. */
  ends(name: string): { kind: string; min: number; max: number; step: number } {
    const param = name.startsWith("$") ? this.file?.params?.[name.slice(1)] : undefined;
    const plug = this.file?.inputs?.[name];
    const kind = param?.type ?? (plug ? plugKind(plug) : "unipolar");
    const size = param?.options?.length ?? (plug ? plugSize(plug) : null) ?? 2;
    const max = kind === "selector" ? size - 1 : 1;
    const step = kind === "selector" || kind === "on_off" ? 1 : 0.01;
    return { kind, min: kind === "bipolar" ? -1 : 0, max, step };
  }

  turn(name: string, value: number) {
    this.turned = { ...this.turned, [name]: value };
    this.desk.link.turn(name, value);
  }

  press(note: number) {
    const held = this.keys.includes(note);
    this.keys = held ? this.keys.filter((key) => key !== note) : [...this.keys, note];
    if (this.into !== undefined) this.desk.link.play(this.into, note, held ? undefined : 100);
  }

  playInto(name: string) {
    for (const note of this.keys) if (this.into) this.desk.link.play(this.into, note);
    this.#into = name;
    for (const note of this.keys) this.desk.link.play(name, note, 100);
  }

  /** Begins the trial again with the patch as it is now. Returns what ends it. */
  try(): () => void {
    const { link } = this.desk;
    const { played, tempo, into, knobs, ears, hold } = this;
    const { isOn } = ears;
    const timer = setTimeout(() => {
      if (!played) return void this.rest();
      ears.begin(hold);
      link.try(played.file, tempo ?? "120bpm", isOn);
      for (const name of knobs) {
        // A parameter begins with its own value.
        if (!name.startsWith("$") || this.turned[name] !== undefined) {
          link.turn(name, Math.min(this.at(name), this.ends(name).max));
        }
      }
      if (into !== undefined) for (const note of this.keys) link.play(into, note, 100);
    }, PAUSE);
    return () => clearTimeout(timer);
  }

  /** Tries nothing any more. */
  rest() {
    this.ears.silence();
    this.desk.link.try(null);
  }

  /** What goes through a point of a line: 0 for what comes in. */
  shown(line: number, point: number): Shown | null {
    const place = this.played?.places.indexOf(line) ?? -1;
    return this.desk.link.trial?.flows?.[place]?.[point] ?? null;
  }
}
