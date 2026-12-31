/** What a control sends, and how it is read. */
import type { Heard, Input, Kind, Value } from "./config";
import { type Doc, add, ccReads, freeName, reads, tidy, turns } from "./doc";
import type { IconName } from "./icons";
import { type Given, readSize } from "./nodes";
import type { Words } from "./words";

export const PLAIN: Record<Kind, IconName> = {
  midi: "midi",
  unipolar: "knob",
  bipolar: "center_knob",
  on_off: "button",
  selector: "selector",
};
export const DEVICE_ICONS = [
  "usb",
  "midi",
  "keyboard",
  "controller",
  "synth",
  "drums",
  "computer",
] as const;
export const CONTROL_ICONS = [
  "knob",
  "center_knob",
  "button",
  "selector",
  "pad",
  "wheel",
  "encoder",
  "switch",
  "pedal",
] as const;

const zone = (value: number, size: number, count: number) =>
  Math.min(size - 1, Math.floor((value * size) / count));

/** What a control reads in a message, before its nodes. `null` for one that
 * says nothing by itself, such as the click of an encoder. */
export function read(input: Input, value: Value | undefined, names: number): Given | null {
  const kind = reads(input);
  const size = kind === "selector" ? readSize(input, names) : 2;
  const given = (value: number) => ({ kind, value, size });
  if (turns(input) || value === undefined) return null;
  if (input.type === "switch") return given(Number(value));
  const raw = Number(value);
  if (input.type === "program") return raw < size ? given(raw) : null;
  // What each kind of message goes up to.
  const bend = input.type === "pitchbend";
  const count = bend ? 16384 : input.type === "adc" ? 1024 : 128;
  const from0 = bend ? raw + 8192 : raw;
  switch (kind) {
    case "selector":
      return given(zone(from0, size, count));
    case "on_off":
      return given(Number(input.type === "note" ? raw > 0 : raw >= 64));
    case "bipolar": {
      const middle = count / 2;
      const away = from0 - middle;
      return given(away / (away < 0 ? middle : middle - 1));
    }
    default:
      return given(from0 / (count - 1));
  }
}

/** A release leaves the velocity as it was, unless the file asks for 0. */
export const isKept = (input: Input, value: Value | undefined) =>
  input.type === "note" && input.as === "unipolar" && input.release !== "zero" && value === 0;

/** What the control sends, as it is written in the files. */
export function rawText(input: Input, value: Value, w: Words): string {
  switch (input.type) {
    case "cc":
      return `CC ${input.cc} = ${value}`;
    case "note":
      return value === 0 ? `note ${input.note} ${w.devices.released}` : `note ${input.note} = ${value}`;
    case "encoder":
      return Number(value) < 0 ? w.devices.clickLeft : w.devices.clickRight;
    case "switch":
      return value ? w.on : w.off;
    case "adc":
      return `${value} / 1023`;
    default:
      return `${w.messages[input.type as "pitchbend"] ?? input.type} = ${value}`;
  }
}

const BASES: Record<string, string> = {
  cc: "knob",
  note: "pad",
  pitchbend: "wheel",
  aftertouch: "pressure",
  program: "program",
};

/** The control of a message, as it is first read. `null` if it cannot be one:
 * some CCs are commands, and a release comes after a press. */
export function learned(source: string, heard: Heard): Input | null {
  const { type = "", channel, cc, note, value } = heard;
  if (!(type in BASES) || channel === undefined) return null;
  if (type === "cc" && (cc === undefined || ccReads(cc) === null)) return null;
  if (type === "note" && !value) return null;
  const input: Input = { type, source, channel };
  if (cc !== undefined) input.cc = cc;
  if (note !== undefined) input.note = note;
  input.exclusive = true;
  if (type === "note") input.icon = "pad";
  if (type === "pitchbend") input.icon = "wheel";
  return input;
}

/** Adds what has been learned, and returns its name. */
export function addLearned(doc: Doc, control: Input): string {
  const name = freeName(doc, BASES[control.type] ?? "control", "inputs");
  add(doc, name, "inputs", control);
  return name;
}

/** Whether a CC received for one click to the right can be that of an encoder. */
export const isClick = (value: number) => [1, 127, 65, 63].includes(value);

/** Whether these two values are one click each way. */
export const areClicks = (right: number, left: number) =>
  ["1 127", "127 1", "65 63", "63 65", "1 65", "65 1"].includes(`${right} ${left}`);

/** How many clicks a message makes, positive to the right. */
export function clicksOf(input: Input, value: Value): number {
  const now = Number(value);
  const { right, left } = input;
  if (right === undefined || left === undefined) return now;
  // Three ways to write a number and its direction in 7 bits.
  const pair = [right, left].sort((a, b) => a - b).join(" ");
  const up = right === 1 || right === 65 ? 1 : -1;
  if (pair === "1 127") return up * (now < 64 ? now : now - 128);
  if (pair === "63 65") return up * (now - 64);
  return (right === 1 ? 1 : -1) * (now < 64 ? now : 64 - now);
}

/** Makes a knob an endless encoder. */
export function makeEndless(input: Input, right: number, left: number) {
  Object.assign(input, { right, left });
  if (input.as === "on_off") delete input.as;
  if (reads(input) === "on_off") input.as = "unipolar";
  tidy(input);
}

/** Makes it a knob again. */
export function makePlain(input: Input) {
  delete input.right;
  delete input.left;
  delete input.steps;
  if (input.icon === "encoder") delete input.icon;
}

/** Makes the same control go up the other way. */
export function reverse(input: Input) {
  if (input.pins) input.pins = [...input.pins].reverse();
  const { right, left } = input;
  if (right === undefined || left === undefined) return;
  [input.right, input.left] = [left, right];
}

/** From one end to the other. */
export const SPEEDS = { fast: 32, usual: 64, fine: 127 } as const;
