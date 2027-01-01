/** The settings of the nodes of a patch, and the parameters that they take. */
import type { ParamFile, ParamKind, PatchNode } from "./config";
import { MARGIN, THRESHOLD } from "./nodes";
import type { Point } from "./patch";

/** What a setting is. */
export type Amount =
  | "share"
  | "number"
  | "duration"
  | "switch"
  | "word"
  | "channel"
  | "note"
  | "cc"
  | "semitones"
  | "intervals"
  | "bank"
  | "count";

export interface Setting {
  key: string;
  /** Its place, if `key` is a list. */
  at?: number;
  amount: Amount;
  min: number;
  max: number;
  /** What the node does without it. */
  usual?: unknown;
  /** The choices of a `word`. */
  words?: string[];
  /** No parameter can take its place. */
  fixed?: boolean;
  /** A `number` that cannot go beyond its limits. */
  limited?: boolean;
  /** The node can do without it. What it is when it is first asked for. */
  first?: unknown;
}

const LIMITS: Record<Amount, [number, number]> = {
  share: [0, 1],
  number: [-1, 1],
  duration: [0, 60],
  switch: [0, 1],
  word: [0, 0],
  channel: [1, 16],
  note: [0, 127],
  cc: [0, 127],
  semitones: [-127, 127],
  intervals: [-127, 127],
  bank: [0, 16383],
  count: [0, 127],
};

const set = (key: string, amount: Amount, usual?: unknown, more: Partial<Setting> = {}): Setting => {
  const [min, max] = LIMITS[amount];
  return { key, amount, min, max, usual, ...more };
};
const ends = (key: string, amount: Amount, more: Partial<Setting> = {}) =>
  [0, 1].map((at) => set(key, amount, undefined, { at, ...more }));

const channel = set("channel", "channel");
/** Without it, all the channels count. */
const oneChannel = set("channel", "channel", undefined, { first: 1 });
export const ORDERS = ["up", "down", "up_down", "up_down_twice", "played", "random", "chord"];
export const SHAPES = ["sine", "triangle", "saw", "square", "random", "drift"];
/** Above the highest note. */
export const ABOVE = 128;

/** What can be set the same way in every node. The others have an editor of
 * their own. */
const SETTINGS: Record<string, Setting[]> = {
  set_channel: [channel],
  split: [
    set("first", "note", 0),
    set("below", "note", ABOVE, { max: ABOVE }),
  ],
  transpose: [set("semitones", "semitones")],
  chord: [set("intervals", "intervals")],
  scale: [
    set("root", "note"),
    set("intervals", "intervals"),
    set("outside", "word", "move", { words: ["move", "drop"], fixed: true }),
  ],
  velocity: ends("out", "number"),
  arpeggiator: [
    set("step", "duration"),
    set("order", "word", "up", { words: ORDERS }),
    set("octaves", "count", 1, { min: 1, max: 4 }),
    set("gate", "share", 0.5),
    set("swing", "share", 0),
    set("hold", "switch", false),
    set("hits", "count", undefined, { max: 32 }),
    set("steps", "count", undefined, { min: 1, max: 32 }),
    set("offset", "count", 0, { max: 31 }),
  ],
  delay: [set("time", "duration")],
  envelope: [
    set("attack", "duration", "0ms"),
    set("decay", "duration", "0ms"),
    set("sustain", "share", 1),
    set("release", "duration", "0ms"),
    set("velocity", "share", 0),
    set("retrigger", "switch", true),
    set("one_shot", "switch", false),
  ],
  lfo: [
    set("period", "duration"),
    set("shape", "word", "sine", { words: SHAPES }),
    set("type", "word", "unipolar", { words: ["unipolar", "bipolar"], fixed: true }),
    set("depth", "share", 1),
    set("symmetry", "share", 0.5),
    set("phase", "share", 0),
    set("retrigger", "switch", true),
  ],
  from_cc: [set("cc", "cc"), oneChannel],
  from_pitchbend: [oneChannel],
  from_aftertouch: [oneChannel],
  range: ends("out", "number"),
  steps: [set("count", "count", undefined, { min: 2, max: 128 })],
  smooth: [set("time", "duration")],
  to_cc: [set("cc", "cc"), channel],
  to_note: [set("note", "note"), channel, set("velocity", "share", 100 / 127)],
  to_pitchbend: [channel],
  to_aftertouch: [channel],
  to_program: [channel, set("bank", "bank", undefined, { first: [0, 0] })],
  to_on_off: [
    set("threshold", "number", THRESHOLD, { limited: true }),
    set("margin", "share", MARGIN),
  ],
  // What it receives says its mode.
  to_selector: [set("positions", "count", undefined, { min: 2, max: 128, fixed: true })],
  to_duration: ends("out", "duration", { fixed: true }),
};

const RHYTHM = ["hits", "steps", "offset"];
export const hasRhythm = (node: PatchNode) => RHYTHM.some((key) => node[key] !== undefined);

const isTable = (value: unknown) =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/** Those that have an effect now. `kind` is what the node receives. */
export function settingsOf(node: PatchNode, kind: Point = null): Setting[] {
  const all = SETTINGS[node.node] ?? [];
  switch (node.node) {
    case "arpeggiator":
      return hasRhythm(node) ? all : all.filter(({ key }) => !RHYTHM.includes(key));
    case "lfo": {
      const isSkewed = !["saw", "random", "drift"].includes(String(node.shape));
      const has = ({ key }: Setting) =>
        (key !== "retrigger" || kind !== "none") && (key !== "symmetry" || isSkewed);
      return all.filter(has);
    }
    case "to_program":
      // The one that another input chooses is set in the file.
      return all.filter(({ key }) => key !== "bank" || !isTable(node.bank));
    case "to_on_off":
      return all.map((setting) =>
        setting.key === "threshold" && kind === "unipolar" ? { ...setting, min: 0 } : setting,
      );
    case "velocity":
      // Each point has its own.
      return node.in === undefined ? all : [];
    default:
      return all;
  }
}

/** All the values that a parameter can take the place of. */
export function placesOf(node: PatchNode): Setting[] {
  const points = node.node === "curve" || (node.node === "velocity" && node.in !== undefined);
  if (points && Array.isArray(node.out)) {
    return node.out.map((_, at) => set("out", "number", undefined, { at }));
  }
  if (node.node === "filter") {
    const lists = [
      ["channels", "channel"],
      ["except_channels", "channel"],
      ["cc", "cc"],
      ["except_cc", "cc"],
    ] as const;
    return lists.flatMap(([key, amount]) => {
      const list = node[key];
      if (!Array.isArray(list)) return [];
      return list.map((_, at) => set(key, amount, undefined, { at }));
    });
  }
  return (SETTINGS[node.node] ?? []).filter(({ fixed }) => !fixed);
}

export function read(node: PatchNode, { key, at, usual }: Setting): unknown {
  const value = node[key];
  if (value === undefined) return usual;
  return at === undefined ? value : (value as unknown[])[at];
}

/** What is usual is not written. */
export function write(node: PatchNode, setting: Setting, value: unknown) {
  const { key, at, usual } = setting;
  if (at !== undefined) {
    node[key] = (node[key] as unknown[]).map((old, place) => (place === at ? value : old));
  } else if (value === undefined || value === usual) delete node[key];
  else node[key] = value;
  // It needs one of them.
  if (node.node === "split" && node.first === undefined && node.below === undefined) node.first = 0;
}

/** The name of the parameter that takes the place of a value. */
export const paramIn = (value: unknown): string | null =>
  typeof value === "string" && value.startsWith("$") ? value.slice(1) : null;

const TAKES: Record<Amount, ParamKind[]> = {
  share: ["unipolar"],
  number: ["unipolar", "bipolar"],
  duration: ["duration"],
  switch: ["on_off"],
  word: [],
  channel: ["channel"],
  note: ["note"],
  cc: ["cc"],
  semitones: ["semitones"],
  intervals: ["intervals"],
  bank: ["bank"],
  count: [],
};

/** Whether a value can be used here. */
export function isValid(setting: Setting, value: unknown): boolean {
  const { amount, words, min, max } = setting;
  if (amount === "switch") return typeof value === "boolean";
  if (amount === "word") return words?.includes(String(value)) ?? false;
  if (amount === "duration") return parseTime(value) !== null;
  if (amount === "intervals") return Array.isArray(value) && value.every(Number.isInteger);
  if (amount === "bank" && Array.isArray(value)) {
    return value.length === 2 && value.every((part) => Number.isInteger(part) && part >= 0 && part < 128);
  }
  if (typeof value !== "number") return false;
  if (amount === "number" && !setting.limited) return true;
  return value >= min && value <= max && (amount === "share" || amount === "number" || Number.isInteger(value));
}

export function fitsSetting(param: ParamFile, setting: Setting): boolean {
  if (setting.fixed) return false;
  if (param.type !== "selector") return TAKES[setting.amount].includes(param.type);
  const options = param.options ?? [];
  return options.length > 0 && options.every((option) => isValid(setting, option));
}

/** The type of a parameter that each route sets once. */
export const onceKind = ({ amount }: Setting): ParamKind | null =>
  (TAKES[amount][0] ?? null) as ParamKind | null;

/** What a parameter is, when no setting tells it. */
export function settingOf(param: ParamFile): Setting | null {
  const amounts = Object.entries(TAKES) as [Amount, ParamKind[]][];
  const [amount] = amounts.find(([, kinds]) => kinds.includes(param.type)) ?? [];
  if (param.type === "bipolar") return set("default", "number");
  return amount ? set("default", amount) : null;
}

/** Durations: a number with its unit, or a note value. */
export type Unit = "ms" | "s" | "Hz" | "bpm" | "note";
export const UNITS: Unit[] = ["ms", "s", "Hz", "bpm", "note"];
export interface Time {
  unit: Unit;
  /** The number, or the note value as it is written. */
  value: string;
}

export function parseTime(text: unknown): Time | null {
  if (typeof text !== "string") return null;
  if (/^\d+\/(1|2|4|8|16|32|64)[t.]?$/.test(text)) return { unit: "note", value: text };
  const [, value, unit] = /^(\d+\.?\d*|\.\d+)(ms|s|Hz|bpm)$/.exec(text) ?? [];
  return value === undefined ? null : { unit: unit as Unit, value };
}

export const NOTES = ["1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64"].flatMap((note) =>
  note === "1/1" ? [note] : [`${note}.`, note, `${note}t`],
);

/** In seconds. A note value counts for the tempo `beat`, in seconds. */
export function seconds(time: Time, beat = 0.5): number {
  if (time.unit === "note") {
    const [count = 1, division = 1] = time.value.split("/").map(Number.parseFloat);
    const factor = time.value.endsWith("t") ? 2 / 3 : time.value.endsWith(".") ? 1.5 : 1;
    return ((beat * 4 * count) / division) * factor;
  }
  const value = Number(time.value);
  return { ms: value / 1000, s: value, Hz: 1 / value, bpm: 60 / value }[time.unit];
}

const short = (value: number) => `${Number(value.toPrecision(3))}`;

/** The same duration with another unit, or the nearest note value. */
export function converted(time: Time, unit: Unit, beat = 0.5): string {
  const length = seconds(time, beat);
  if (unit === "note") {
    const far = (note: string) =>
      Math.abs(Math.log(seconds({ unit: "note", value: note }, beat) / (length || 0.01)));
    return NOTES.reduce((best, note) => (far(note) < far(best) ? note : best));
  }
  if (!Number.isFinite(length)) return `1${unit}`;
  const value = { ms: length * 1000, s: length, Hz: 1 / length, bpm: 60 / length }[unit];
  return Number.isFinite(value) ? `${short(value)}${unit}` : `1${unit}`;
}
