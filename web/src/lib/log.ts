/** What the log shows of each message, and how they are put together. */
import { noteName } from "./face";
import type { Words } from "./words";

/** What the engine has received or sent, in its order. */
export interface Noted {
  type: string;
  /** In seconds, for the engine. */
  at?: number;
  /** The input: that of a device, or a control wired to the Pi. */
  from?: string;
  to?: string;
  channel?: number;
  cc?: number;
  note?: number;
  value?: number | boolean;
  /** What sends it, if it is not what was received. */
  by?: string;
  scene?: string;
  /** It comes from the last one without this. */
  follows?: boolean;
  /** Its device has not received it. */
  lost?: boolean;
}

/** One message, or several of the same control. */
export interface Entry {
  noted: Noted;
  /** The first value, the last one, and how far it went. */
  first: number;
  last: number;
  low: number;
  high: number;
  count: number;
}

/** What is received, with all that it makes the engine send. */
export interface Block {
  id: number;
  /** When it began, and when it last moved. */
  at: number;
  last: number;
  /** That of the control, if it is only its movement. */
  key: string | null;
  entries: Entry[];
}

/** How many messages are kept, at least. */
const ROOM = 500;
/** A control that stops for this long, in seconds, begins another line. */
const REST = 1;
const ADC_MAX = 1023;

export const KINDS = ["note", "cc", "bend", "program", "wired", "system"] as const;
export type Kind = (typeof KINDS)[number];

const WIRED = ["adc", "switch", "encoder"];
/** With the lowest and the highest value of each one. */
const ENDS: Record<string, [number, number]> = {
  cc: [0, 127],
  pitchbend: [-8192, 8191],
  aftertouch: [0, 127],
  pressure: [0, 127],
  adc: [0, ADC_MAX],
};
/** What comes all at once is not a movement. */
const AT_ONCE = ["scene", "connected", "unplugged", "panic"];

export function kindOf({ type, by }: Noted): Kind {
  if (by === "panic") return "system";
  if (type === "note" || type === "cc" || type === "program") return type;
  if (WIRED.includes(type)) return "wired";
  return type in ENDS ? "bend" : "system";
}

/** The Pi stands for everything that is wired to it. */
export const PI = "pi";
/** As the engine names them, or `PI`. `null` for what comes from no device. */
export function deviceOf({ type, from, to }: Noted): string | null {
  if (to !== undefined) return `output ${to}`;
  if (from === undefined) return null;
  return WIRED.includes(type) ? PI : `input ${from}`;
}

/** What makes two messages one movement. */
function keyOf(noted: Noted): string | null {
  const { type, from, to, channel, cc, note, by, follows, lost } = noted;
  if (!(type in ENDS || type === "encoder") || (by && AT_ONCE.includes(by))) return null;
  return JSON.stringify([type, from, to, channel, cc, note, by, follows, lost]);
}

function entryOf(noted: Noted): Entry {
  const value = Number(noted.value ?? 0);
  return { noted, first: value, last: value, low: value, high: value, count: 1 };
}

function join(entry: Entry, { last, low, high }: Entry): Entry {
  const sum = entry.noted.type === "encoder" ? entry.last + last : last;
  return {
    ...entry,
    last: sum,
    low: Math.min(entry.low, low),
    high: Math.max(entry.high, high),
    count: entry.count + 1,
  };
}

function merge(block: Block, more: Block): Block {
  const entries = [...block.entries];
  for (const entry of more.entries) {
    const key = keyOf(entry.noted);
    const place = entries.findIndex(({ noted }) => keyOf(noted) === key);
    const old = entries[place];
    if (old) entries[place] = join(old, entry);
    else entries.push(entry);
  }
  return { ...block, last: more.last, entries };
}

/** Puts each message with what it follows. */
function gather(lines: Noted[], next: number): Block[] {
  const blocks: Block[] = [];
  let head: Noted | null = null;
  for (const noted of lines) {
    const block = blocks.at(-1);
    const key = keyOf(noted);
    const at = noted.at ?? block?.at ?? 0;
    const isSame =
      head !== null &&
      block?.key === null &&
      key === null &&
      head.to !== undefined &&
      noted.to !== undefined &&
      block.at === at &&
      head.by === noted.by &&
      head.scene === noted.scene;
    if (block && (noted.follows || isSame)) {
      block.entries.push(entryOf(noted));
      if (key === null) block.key = null;
      continue;
    }
    head = noted;
    blocks.push({ id: next++, at, last: at, key, entries: [entryOf(noted)] });
  }
  return blocks;
}

/** The newest ones come first. */
export function add(blocks: readonly Block[], lines: Noted[]): Block[] {
  const all = [...blocks];
  for (const block of gather(lines, (blocks[0]?.id ?? 0) + 1)) {
    let place = -1;
    if (block.key !== null) {
      // Until something that is not a movement.
      for (const [at, { key, last }] of all.entries()) {
        if (key === null) break;
        if (key === block.key && block.at >= last && block.at - last <= REST) {
          place = at;
          break;
        }
      }
    }
    const old = all[place];
    if (old) all[place] = merge(old, block);
    else all.unshift(block);
  }
  let count = 0;
  const end = all.findIndex(({ entries }) => (count += entries.length) >= ROOM);
  return end < 0 ? all : all.slice(0, end + 1);
}

/** The notes that each output holds, by channel. */
export type Held = Record<string, readonly string[]>;

export function hold(held: Held, lines: Noted[]): Held {
  let all = held;
  for (const { type, to, channel, note, cc, value, lost } of lines) {
    // What has not been seen could have released them.
    if (type === "loaded" || type === "missed") all = {};
    if (to === undefined) continue;
    const old = all[to] ?? [];
    const key = `${channel} ${note}`;
    let now = old;
    if (type === "note") {
      now = old.filter((each) => each !== key);
      if (value && !lost) now = [...now, key];
    } else if (type === "cc" && cc !== undefined && (cc === 120 || cc >= 123)) {
      now = old.filter((each) => !each.startsWith(`${channel} `));
    }
    if (now.length !== old.length || type === "note") all = { ...all, [to]: now };
  }
  return all;
}

/** In words, for the outputs that are shown. */
export function heldText(held: Held, outputs: readonly string[], w: Words): string {
  const texts = outputs.flatMap((name) => {
    const notes = held[name] ?? [];
    if (!notes.length) return [];
    const names = notes.slice(0, 8).map((key) => noteName(Number(key.split(" ")[1])));
    return [w.log.held(name, [...names, ...(notes.length > 8 ? ["…"] : [])].join(" "), notes.length)];
  });
  return texts.join(" ") || (outputs.length ? w.log.noneHeld : "");
}

export interface Wanted {
  devices: readonly string[];
  /** The kinds that are not shown. */
  hidden: readonly Kind[];
  /** `null` for all of them. */
  channel: number | null;
}

/** What says that something is missing has no device, and is always shown. */
export function isWanted(noted: Noted, { devices, hidden, channel }: Wanted): boolean {
  if (noted.type === "missed") return true;
  const device = deviceOf(noted);
  return (
    (device === null || devices.includes(device)) &&
    !hidden.includes(kindOf(noted)) &&
    (channel === null || noted.channel === channel)
  );
}

export interface Line {
  id: string;
  at: number;
  /** Since the block that is shown under it. Only for the first line of a block. */
  gap: number | null;
  /** The first of its block, and the last. */
  first: boolean;
  last: boolean;
  /** What it comes from is the first line. */
  follows: boolean;
  from: string | null;
  to: string | null;
  by: string;
  channel: string;
  word: string;
  code: string;
  hint: string;
  value: string;
  /** How many messages it stands for, or what became of it. */
  more: string;
  bar: { left: number; width: number; color: string } | null;
  dim: boolean;
  /** Each message of a panic. */
  details: string[] | null;
}

const signed = (value: number) => `${value}`.replace("-", "−");

function byText({ by, scene }: Noted, w: Words): string {
  if (by === undefined) return "";
  const { causes } = w.log;
  const name =
    by === "scene"
      ? causes.scene(scene ?? "")
      : by === "switch" || by === "connected" || by === "unplugged"
        ? causes[by]
        : by === "panic"
          ? w.panic
          : ((w.patch.nodes as Record<string, [string, string] | undefined>)[by]?.[0] ?? by);
  return w.log.by(name);
}

/** What it says, without its device. */
function said(entries: Entry[], w: Words) {
  const l = w.log;
  const [{ noted, first, last, low, high, count }] = entries as [Entry];
  const { type, cc, note, value } = noted;
  const text = { word: "", code: "", hint: "", value: "", more: "", bar: null as Line["bar"] };
  const messages = entries.reduce((sum, { count }) => sum + count, 0);
  const ends = ENDS[type];
  if (type === "note") {
    const notes = entries.map(({ noted }) => noted.note ?? 0);
    text.word = value ? l.noteOn : l.noteOff;
    text.code = notes.map(noteName).join(" ");
    text.hint = notes.join(" ");
    text.value = value ? l.velocity(Number(value)) : "";
  } else if (ends) {
    const [lowest, highest] = ends;
    const show = (value: number) => (type === "adc" ? w.percent((value / ADC_MAX) * 100) : signed(value));
    const at = (value: number) => ((value - lowest) / (highest - lowest)) * 100;
    text.value = count > 1 ? `${show(first)} → ${show(last)}` : show(last);
    text.more = count > 1 && type !== "adc" ? l.messages(messages) : "";
    const color = type === "pitchbend" ? "bipolar" : "unipolar";
    text.bar = { left: Math.min(at(low), 97), width: Math.max(at(high) - at(low), 3), color: `var(--${color})` };
    if (type === "cc") {
      text.word = "CC";
      text.code = `${cc}`;
      text.hint = w.board.ccs[`${cc}`] ?? "";
    } else if (type === "pressure") {
      text.word = l.names.pressure;
      text.code = noteName(note ?? 0);
    } else text.word = type === "adc" ? (noted.from ?? "") : l.names[type as "pitchbend" | "aftertouch"];
  } else if (type === "switch") {
    text.word = noted.from ?? "";
    text.value = value ? w.on : w.off;
  } else if (type === "encoder") {
    text.word = noted.from ?? "";
    text.value = last > 0 ? `+${last}` : signed(last);
  } else if (type === "missed") {
    text.word = l.missed(Number(value));
    text.hint = l.missedHelp;
  } else {
    text.word = (l.names as Record<string, string>)[type] ?? l.names.other;
    if (type === "sysex") text.value = l.bytes(Number(value));
    else if (value !== undefined) text.value = `${value}`;
  }
  return text;
}

/** Whether both are parts of the same line: a chord, or a panic. */
function isOne(a: Noted, b: Noted): boolean {
  if (a.to !== b.to || a.from !== b.from || a.by !== b.by || a.lost !== b.lost) return false;
  if (a.follows !== b.follows) return false;
  if (a.by === "panic") return true;
  return a.type === "note" && b.type === "note" && a.value === b.value && a.channel === b.channel;
}

function lineOf(entries: Entry[], w: Words) {
  const [{ noted }] = entries as [Entry];
  const channels = new Set(entries.map(({ noted }) => noted.channel));
  const isPanic = noted.by === "panic";
  const text = isPanic
    ? { word: w.panic, code: "", hint: "", value: w.log.messages(entries.length), more: "", bar: null }
    : said(entries, w);
  // A panic that is not sent is not one that is sent.
  const lost = noted.lost ? w.log.notSent : "";
  const isWired = deviceOf(noted) === PI;
  return {
    ...text,
    value: text.value || lost,
    more: text.value ? lost || text.more : "",
    from: isWired ? PI : (noted.from ?? null),
    to: noted.to ?? null,
    by: isPanic ? "" : byText(noted, w),
    channel: channels.size === 1 && noted.channel !== undefined ? `${noted.channel}` : "",
    dim: !!noted.lost || (noted.type === "note" && !noted.value && !isPanic),
    details: isPanic
      ? entries.map((entry) => {
          const { word, code, value } = said([entry], w);
          const isNote = entry.noted.type === "note";
          return `${[word, code].filter(Boolean).join(" ")}${isNote ? "" : ` = ${value}`}`;
        })
      : null,
  };
}

function linesIn({ id, at, entries }: Block, wanted: Wanted, w: Words): Line[] {
  const groups: Entry[][] = [];
  for (const entry of entries) {
    if (!isWanted(entry.noted, wanted)) continue;
    const group = groups.at(-1);
    if (group?.[0] && isOne(group[0].noted, entry.noted)) group.push(entry);
    else groups.push([entry]);
  }
  const isHeaded = groups[0]?.[0] === entries[0];
  return groups.map((group, place) => ({
    id: `${id} ${place}`,
    at,
    gap: null,
    first: place === 0,
    last: place === groups.length - 1,
    follows: isHeaded && place > 0 && !!group[0]?.noted.follows,
    ...lineOf(group, w),
  }));
}

/** The lines that have already been made, for the same filters and language. */
export type Made = WeakMap<Block, Line[]>;

/** What is shown of them, the newest first. A line that has not changed is the same
 * object, so that the page does not draw it again. */
export function linesOf(blocks: readonly Block[], wanted: Wanted, w: Words, made: Made = new WeakMap()): Line[] {
  const all = blocks.map((block) => {
    const lines = made.get(block) ?? linesIn(block, wanted, w);
    made.set(block, lines);
    return lines;
  });
  const shown = all.filter((lines) => lines.length > 0);
  for (const [place, lines] of shown.entries()) {
    const [first] = lines;
    const older = shown[place + 1]?.[0];
    const gap = first && older ? first.at - older.at : null;
    if (first && first.gap !== gap) lines[0] = { ...first, gap };
  }
  return shown.flat();
}

/** A time between two lines. */
export function gapText(gap: number, w: Words): string {
  return gap < 1 ? `+${Math.round(gap * 1000)}\u00a0ms` : `+${w.number(gap)}\u00a0s`;
}

/** To paste somewhere else. */
export function textOf(lines: readonly Line[], name: (device: string) => string, time: (at: number) => string, w: Words): string {
  const l = w.log;
  return lines
    .map((line) => {
      const way = line.to !== null ? `${l.to} ${line.to}` : line.from !== null ? `${l.from} ${name(line.from)}` : "";
      const parts = [
        time(line.at),
        `${line.follows ? "  ↳ " : ""}${[line.by, way].filter(Boolean).join(" ")}`,
        line.channel && w.channel(line.channel),
        [line.word, line.code].filter(Boolean).join(" "),
        line.value,
        line.more,
        line.details?.join(", "),
      ];
      return parts.filter(Boolean).join("  ");
    })
    .join("\n");
}
