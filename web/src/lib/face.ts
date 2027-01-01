/** What a node says of itself without being opened, and what its cable carries. */
import type { Messages, PatchNode, Shown } from "./config";
import { type Carried, nameOf, operands } from "./patch";
import { THRESHOLD } from "./nodes";
import { ABOVE, hasRhythm, paramIn, parseTime } from "./settings";
import type { Words } from "./words";

const NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/** 60 is C3. */
export const noteName = (note: number): string =>
  `${NAMES[note % 12]}${Math.floor(note / 12) - 2}`.replace("-", "−");

const signed = (value: number) => `${value}`.replace("-", "−");
export const percent = (value: number, w: Words) =>
  w.percent(value * 100, Number.isInteger(Number((value * 100).toFixed(1))) ? 0 : 1);

/** A place in a file. */
export const placeText = (file: string, line: number | null, w: Words) =>
  line === null ? file : w.atLine(file, line);

/** A duration in seconds. */
export function timeText(time: number, w: Words): string {
  return time < 1 ? `${w.number(time * 1000)}\u00a0ms` : `${w.number(time)}\u00a0s`;
}

function messageText({ type, number, value }: Messages["last"][number], w: Words): string {
  const word = w.messages[type];
  if (type === "program") return `${word} ${value}`;
  return `${word}${number === null ? "" : ` ${number}`} = ${signed(value)}`;
}

/** The notes that sound, then the other messages. */
export function messagesText({ notes, last }: Messages, w: Words, most = 3): string[] {
  const names = notes.length > 4 ? [w.patch.notes(notes.length)] : [notes.map(noteName).join(" ")];
  return [...names, ...last.slice(0, most).map((message) => messageText(message, w))].filter(Boolean);
}

export function shownText(shown: Shown | null, w: Words): string {
  if (!shown) return "";
  if (shown.midi) return messagesText(shown.midi, w, 1)[0] ?? "";
  if (shown.on_off !== undefined) return shown.on_off ? w.on : w.off;
  if (shown.selector !== undefined) return `${shown.selector}`;
  if (shown.duration !== undefined) return timeText(shown.duration, w);
  return w.percent((shown.unipolar ?? shown.bipolar ?? 0) * 100);
}

/** A value of a setting as it is written: that of a parameter is its name. */
export function settingText(value: unknown, w: Words): string {
  if (typeof value === "string") {
    const time = parseTime(value);
    if (!time) return paramIn(value) ?? w.patch.words[value] ?? value;
    return time.unit === "note" ? value : value.replace(/[a-zA-Z]+$/, "\u00a0$&");
  }
  if (typeof value === "boolean") return value ? w.on : w.off;
  if (Array.isArray(value)) return value.map((each) => settingText(each, w)).join(" ");
  return typeof value === "number" ? signed(value) : "";
}

export interface Face {
  /** The main setting. */
  main: string;
  /** What it is, or the other settings. */
  small: string;
}

const list = (value: unknown, w: Words): string => settingText([value].flat(), w).replaceAll(" ", ", ");

function filterFace(node: PatchNode, w: Words): Face {
  const kinds = [node.type ?? node.except_type ?? []].flat().map(String);
  const messages = kinds.map((kind) => w.messages[kind as keyof typeof w.messages] ?? kind);
  const but = node.type === undefined && messages.length > 0;
  const parts = [
    ["channels", w.patch.channels, false],
    ["except_channels", w.patch.channels, true],
    ["cc", "CC", false],
    ["except_cc", "CC", true],
  ] as const;
  const others = parts.flatMap(([key, name, isBut]) =>
    node[key] === undefined
      ? []
      : [`${name}\u00a0: ${isBut ? `${w.patch.but.toLowerCase()} ` : ""}${list(node[key], w)}`],
  );
  const main = messages.join(", ");
  if (!main) return { main: others[0] ?? "", small: others.slice(1).join(". ") };
  return { main: but ? `${w.patch.but} ${main}` : main, small: others.join(". ") };
}

export function faceOf(node: PatchNode, w: Words): Face {
  const p = w.patch;
  const say = (value: unknown) => settingText(value, w);
  const share = (value: unknown) => (typeof value === "number" ? percent(value, w) : say(value));
  const out = [node.out ?? []].flat();
  const both = (text: (value: unknown) => string) => `${text(out[0])} ${w.devices.to} ${text(out.at(-1))}`;
  const channel = `${p.settings.channel} ${say(node.channel)}`;
  switch (nameOf(node)) {
    case "filter":
      return filterFace(node, w);
    case "split": {
      const [first, below] = [node.first ?? 0, node.below ?? ABOVE];
      const key = (note: unknown) => (typeof note === "number" ? noteName(note) : say(note));
      const end = below === ABOVE ? p.highest : `${w.devices.to} ${key(typeof below === "number" ? below - 1 : below)}`;
      return { main: `${key(first)} ${end}`, small: "" };
    }
    case "set_channel":
      return { main: say(node.channel), small: "" };
    case "transpose":
      return { main: say(node.semitones), small: p.settings.semitones ?? "" };
    case "chord":
      return { main: say(node.intervals), small: p.settings.semitones ?? "" };
    case "scale": {
      const root = typeof node.root === "number" ? noteName(node.root).replace(/−?\d+$/, "") : say(node.root);
      const known = Object.entries(SCALES).find(([, scale]) => `${scale}` === `${node.intervals}`);
      return { main: root, small: (known && p.scales[known[0]]) ?? say(node.intervals) };
    }
    case "velocity":
    case "range":
      return { main: both(share), small: "" };
    case "arpeggiator":
      return {
        main: hasRhythm(node) ? "" : say(node.step),
        // A parameter is shown apart.
        small: [...(hasRhythm(node) ? [node.step] : []), node.order ?? "up"]
          .filter((value) => paramIn(value) === null)
          .map(say)
          .join(", "),
      };
    case "delay":
    case "smooth":
      return { main: say(node.time), small: "" };
    case "steps":
      return { main: say(node.count), small: "" };
    case "to_on_off":
      return { main: share(node.threshold ?? THRESHOLD), small: "" };
    case "to_selector":
      return { main: say(node.positions), small: node.mode === "next" ? p.eachPress : p.positions };
    case "from_cc":
      return { main: say(node.cc), small: node.channel === undefined ? "" : channel };
    case "from_pitchbend":
    case "from_aftertouch":
      return { main: "", small: node.channel === undefined ? "" : channel };
    case "envelope": {
      const times = ["attack", "decay", "release"] as const;
      const given = times.filter((key) => node[key] !== undefined);
      return { main: "", small: given.map((key) => `${p.settings[key]} ${say(node[key])}`).join(", ") };
    }
    case "lfo":
      return { main: "", small: `${say(node.shape ?? "sine")}, ${say(node.period)}` };
    case "calc": {
      const all = [node.with ?? []].flat();
      const numbers = all.filter((value) => typeof value === "number");
      return { main: numbers.map(share).join(", "), small: operands(node).length ? p.with : "" };
    }
    case "to_cc":
      return { main: say(node.cc), small: channel };
    case "to_note":
      return { main: typeof node.note === "number" ? noteName(node.note) : say(node.note), small: channel };
    case "to_pitchbend":
    case "to_aftertouch":
    case "to_program":
      return { main: say(node.channel), small: p.settings.channel ?? "" };
    case "to_duration":
      return { main: both(say), small: "" };
    case "zones":
    case "map": {
      const result = (value: unknown) =>
        typeof value === "number" && node.as !== undefined ? percent(value, w) : say(value);
      return { main: out.length > 4 ? `${out.length}` : out.map(result).join(" / "), small: "" };
    }
    default:
      return { main: "", small: "" };
  }
}

export const CHORDS: Record<string, number[]> = {
  major: [0, 4, 7],
  minor: [0, 3, 7],
  seventh: [0, 4, 7, 10],
  power: [0, 7],
  octave: [0, 12],
};
export const SCALES: Record<string, number[]> = {
  major: [0, 2, 4, 5, 7, 9, 11],
  minor: [0, 2, 3, 5, 7, 8, 10],
  harmonic: [0, 2, 3, 5, 7, 8, 11],
  major5: [0, 2, 4, 7, 9],
  minor5: [0, 3, 5, 7, 10],
  blues: [0, 3, 5, 6, 7, 10],
  dorian: [0, 2, 3, 5, 7, 9, 10],
  phrygian: [0, 1, 3, 5, 7, 8, 10],
  lydian: [0, 2, 4, 6, 7, 9, 11],
  mixolydian: [0, 2, 4, 5, 7, 9, 10],
};

/** The steps of a rhythm that play, or `null` without one. */
export function beatsOf(node: PatchNode): boolean[] | null {
  if (node.node !== "arpeggiator" || !hasRhythm(node)) return null;
  const { hits = 0, steps = 1, offset = 0 } = node;
  if (typeof steps !== "number" || typeof hits !== "number") return null;
  const late = typeof offset === "number" ? offset : 0;
  return Array.from({ length: steps }, (_, step) => {
    const turn = (((step - late) % steps) + steps) % steps;
    return (turn * hits) % steps < hits;
  });
}

type Dot = [number, number];
const waves: Record<string, Dot[]> = {
  triangle: [[0, 0], [0.5, 1], [1, 0]],
  saw: [[0, 0], [1, 1], [1, 0]],
  square: [[0, 0], [0, 1], [0.5, 1], [0.5, 0], [1, 0]],
  random: [[0, 0.3], [0.25, 0.3], [0.25, 0.8], [0.5, 0.8], [0.5, 0.1], [0.75, 0.1], [0.75, 0.6], [1, 0.6]],
  drift: [[0, 0.3], [0.2, 0.75], [0.45, 0.2], [0.7, 0.6], [1, 0.3]],
};

/** The drawing of a node that makes or bends a movement, from 0 to 1 both ways.
 * `null` for the others, or if a parameter hides the shape. */
export function drawingOf(node: PatchNode, kind: Carried | "none" | null): Dot[] | null {
  const numbers = (value: unknown): number[] | null =>
    Array.isArray(value) && value.every((each) => typeof each === "number") ? value : null;
  switch (node.node) {
    case "lfo": {
      if (paramIn(node.shape) !== null) return null;
      const wave = waves[String(node.shape)];
      const sine = Array.from({ length: 25 }, (_, at): Dot => [at / 24, (1 - Math.cos((at * Math.PI) / 12)) / 2]);
      return wave ?? sine;
    }
    case "envelope": {
      const has = (key: string) => {
        const time = parseTime(node[key]);
        return node[key] !== undefined && (!time || Number.parseFloat(time.value) > 0);
      };
      const sustain = typeof node.sustain === "number" ? node.sustain : node.sustain === undefined ? 1 : 0.5;
      const attack = has("attack") ? 0.2 : 0;
      const decay = attack + (has("decay") ? 0.3 : 0);
      return [[0, 0], [attack, 1], [decay, sustain], [0.75, sustain], [has("release") ? 1 : 0.75, 0], [1, 0]];
    }
    case "range":
    case "curve": {
      const [out, at] = [numbers(node.out), node.node === "range" ? [0, 1] : numbers(node.in)];
      if (!out || !at) return null;
      const first = Math.min(...at);
      const low = Math.min(0, ...out);
      const high = Math.max(1, ...out);
      return at.map((x, place) => [
        (x - first) / (1 - first),
        ((out[place] ?? 0) - low) / (high - low),
      ]);
    }
    case "abs":
      return kind === "bipolar" ? [[0, 1], [0.5, 0], [1, 1]] : null;
    case "steps": {
      const { count } = node;
      if (typeof count !== "number") return null;
      return Array.from({ length: count }, (_, at) => at).flatMap((at): Dot[] => [
        [at / count, at / (count - 1)],
        [(at + 1) / count, at / (count - 1)],
      ]);
    }
    case "to_on_off": {
      const threshold = node.threshold ?? THRESHOLD;
      if (typeof threshold !== "number") return null;
      const at = kind === "bipolar" ? (threshold + 1) / 2 : threshold;
      return [[0, 0], [at, 0], [at, 1], [1, 1]];
    }
    case "smooth":
      return [[0, 0], [0.25, 0], [0.75, 1], [1, 1]];
    default:
      return null;
  }
}
