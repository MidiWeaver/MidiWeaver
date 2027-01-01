/** What goes along the lines of a patch, and the nodes that fit there. The
 * server is the judge: this only helps to make something that it accepts. */
import type { FlowFile, Kind, NodeFile, PatchFile, PatchNode, PlugFile } from "./config";
import * as steps from "./nodes";
import { type Setting, paramIn, placesOf, read } from "./settings";

/** What a cable carries. `note` is MIDI with only notes. */
export type Carried = Kind | "note" | "duration";
/** `none` before a movement that runs by itself. `null` when nobody can tell. */
export type Point = Carried | "none" | null;

const MIDI: Carried[] = ["midi", "note"];
const VALUES: Carried[] = ["unipolar", "bipolar", "on_off"];

/** In the order in which they are offered. */
export const NODES = [
  "to_cc",
  "to_note",
  "to_program",
  "to_pitchbend",
  "to_aftertouch",
  "to_duration",
  "to_on_off",
  "to_selector",
  "from_velocity",
  "from_note",
  "from_cc",
  "from_pitchbend",
  "from_aftertouch",
  "filter",
  "split",
  "set_channel",
  "transpose",
  "chord",
  "scale",
  "velocity",
  "arpeggiator",
  "delay",
  "envelope",
  "lfo",
  "range",
  "curve",
  "calc",
  "invert",
  "abs",
  "zones",
  "steps",
  "map",
  "smooth",
] as const;
export type NodeName = (typeof NODES)[number];

/** Whether it makes notes by itself: a button can play one. */
export const makesNotes = (file: PatchFile): boolean =>
  linesOf(file).some(({ flow }) => flow.through?.some(({ node }) => node === "to_note"));

/** The six calculations are shown as one node. */
export const nameOf = (node: PatchNode): NodeName | null => {
  if (steps.isCalculation(node.node)) return "calc";
  return (NODES as readonly string[]).includes(node.node) ? (node.node as NodeName) : null;
};

/** Where the triangle goes that tells `to_cc` from `from_cc`, both named CC. */
export const sideOf = (name: string): "before" | "after" | null =>
  name.startsWith("to_") ? "before" : name.startsWith("from_") ? "after" : null;

export const plugKind = (plug: PlugFile): Kind => (typeof plug === "string" ? plug : plug.type);
export const plugSize = (plug: PlugFile): number | null =>
  typeof plug === "string" ? null : (plug.positions ?? null);

export const plugIn = (file: PatchFile, name: string): PlugFile | undefined =>
  file.inputs?.[name] ?? file.signals?.[name];

function takes(node: PatchNode): (Carried | "none")[] {
  switch (nameOf(node)) {
    case "filter":
    case "split":
    case "set_channel":
    case "transpose":
    case "chord":
    case "scale":
    case "velocity":
    case "arpeggiator":
    case "from_velocity":
    case "from_note":
      return MIDI;
    case "from_cc":
    case "from_pitchbend":
    case "from_aftertouch":
      return ["midi"];
    case "envelope":
      return [...MIDI, "on_off"];
    case "lfo":
      return [...MIDI, "on_off", "none"];
    case "delay":
      return [...MIDI, ...VALUES, "selector"];
    case "to_cc":
    case "to_pitchbend":
    case "smooth":
      return VALUES;
    case "to_aftertouch":
    case "to_duration":
      return ["unipolar", "on_off"];
    case "to_note":
      return ["on_off"];
    case "to_program":
      return ["selector"];
    case null:
      return [];
    default:
      return steps.takes(node as NodeFile);
  }
}

/** What needs notes, and what would do nothing without them. */
const NEEDS_NOTES = [
  "chord",
  "velocity",
  "arpeggiator",
  "envelope",
  "lfo",
  "from_velocity",
  "from_note",
];
const USES_NOTES = [...NEEDS_NOTES, "filter", "split", "transpose", "scale"];

/** Whether there is no note once it has gone through a node. A `from_` node lets
 * those that it does not read go on beside its value. */
function isDeaf(node: PatchNode, isDeafBefore: boolean): boolean {
  switch (node.node) {
    case "to_note":
      return false;
    case "from_velocity":
    case "from_note":
    case "envelope":
    case "lfo":
    case "smooth":
      return true;
    case "filter": {
      const [kept, dropped] = [node.type, node.except_type].map((types) => [types ?? []].flat());
      const isKept = node.type === undefined || kept?.includes("note");
      return isDeafBefore || !isKept || (dropped?.includes("note") ?? false);
    }
    default:
      return isDeafBefore;
  }
}

/** The inputs and signals that a node reads, besides what comes along the line. */
export function operands(node: PatchNode): string[] {
  if (steps.isCalculation(node.node)) {
    return [node.with].flat().filter((name) => typeof name === "string");
  }
  const bank = node.node === "to_program" ? (node.bank as { from?: unknown }) : undefined;
  return typeof bank?.from === "string" ? [bank.from] : [];
}

function gives(file: PatchFile, node: PatchNode, kind: Carried | "none"): Carried {
  switch (nameOf(node)) {
    case "filter":
      // The type, or a list of types.
      return `${node.type}` === "note" ? "note" : (kind as Carried);
    case "envelope":
    case "from_velocity":
    case "from_note":
    case "from_cc":
    case "from_aftertouch":
      return "unipolar";
    case "from_pitchbend":
      return "bipolar";
    case "smooth":
      return kind === "bipolar" ? "bipolar" : "unipolar";
    case "lfo":
      return node.type === "bipolar" ? "bipolar" : "unipolar";
    case "to_note":
      return "note";
    case "to_cc":
    case "to_pitchbend":
    case "to_aftertouch":
    case "to_program":
      return "midi";
    case "to_duration":
      return "duration";
    case "calc": {
      const others = operands(node).map((name) => plugIn(file, name));
      const isBipolar = others.some((plug) => plug && plugKind(plug) === "bipolar");
      return isBipolar ? "bipolar" : steps.gives(node as NodeFile, kind as Kind);
    }
    case "invert":
    case "range":
    case "curve":
    case "abs":
    case "zones":
    case "steps":
    case "map":
    case "to_on_off":
    case "to_selector":
      return steps.gives(node as NodeFile, kind as Kind);
    default:
      return kind as Carried;
  }
}

export type Target = { what: "output" | "signal" | "param" | null; name: string; wants: Carried[] };

const RECEIVES: Record<string, Carried[]> = {
  midi: MIDI,
  unipolar: ["unipolar", "on_off"],
  bipolar: ["bipolar"],
  on_off: ["on_off"],
  selector: ["selector"],
  duration: ["duration"],
};

/** Where a line goes, and what it must end with. */
export function targetOf(file: PatchFile, to: string): Target {
  const name = paramIn(to);
  if (name !== null) {
    const param = file.params?.[name];
    return { what: param ? "param" : null, name, wants: RECEIVES[param?.type ?? ""] ?? [] };
  }
  const signal = file.signals?.[to];
  if (signal) return { what: "signal", name: to, wants: RECEIVES[plugKind(signal)] ?? [] };
  return file.outputs && Object.hasOwn(file.outputs, to)
    ? { what: "output", name: to, wants: MIDI }
    : { what: null, name: to, wants: [] };
}

export interface Line {
  flow: FlowFile;
  /** Before the first node, between two of them, and at the end. */
  kinds: Point[];
  /** Where there is MIDI without any note. */
  deaf: boolean[];
  /** How many positions there are at each of these places, for a position. */
  sizes: (number | null)[];
  /** The first node that cannot be there. */
  broken: number | null;
  target: Target;
  /** `open` if it does not end with what it should. */
  state: "whole" | "open" | "broken";
}

/** The first node whose place is wrong, whatever it receives. */
function misplaced(flow: FlowFile, kinds: Point[], target: Target): number | null {
  let [delayed, arpeggiated, moves, combined] = [false, false, false, false];
  const isValue = target.what === "param" || (target.what === "signal" && !target.wants.includes("midi"));
  const isWrong = (node: PatchNode, place: number): boolean => {
    const name = node.node;
    const reads = operands(node).length > 0;
    const holds = name === "delay" || name === "arpeggiator";
    const isMove = name === "envelope" || name === "lfo" || name === "smooth";
    const wrong =
      (holds && isValue) ||
      (name === "delay" && moves) ||
      (reads && delayed && !moves) ||
      ((isMove || name === "arpeggiator") && (combined || moves)) ||
      (name === "arpeggiator" && arpeggiated);
    combined ||= reads;
    delayed ||= name === "delay";
    arpeggiated ||= name === "arpeggiator";
    moves ||= isMove;
    return wrong && kinds[place] !== null;
  };
  const found = (flow.through ?? []).findIndex(isWrong);
  return found < 0 ? null : found;
}

export function lineOf(file: PatchFile, flow: FlowFile): Line {
  const source = flow.from === undefined ? undefined : plugIn(file, flow.from);
  const kinds: Point[] = [flow.from === undefined ? "none" : source ? plugKind(source) : null];
  const sizes = [source ? plugSize(source) : null];
  const isMidi = (kind: Point | undefined) => kind === "midi" || kind === "note";
  const deaf = [!isMidi(kinds[0])];
  let broken: number | null = null;
  for (const [place, node] of (flow.through ?? []).entries()) {
    const kind = kinds[place] ?? null;
    const isLost =
      deaf[place] === true &&
      isMidi(kind) &&
      (NEEDS_NOTES.includes(node.node) || (node.node === "filter" && `${node.type}` === "note"));
    const fits = kind !== null && takes(node).includes(kind) && !isLost;
    if (!fits && kind !== null) broken ??= place;
    kinds.push(fits ? gives(file, node, kind) : null);
    deaf.push(isDeaf(node, deaf[place] ?? false));
    const isChosen = nameOf(node) === "map" || nameOf(node) === "zones";
    if (nameOf(node) === "to_selector") {
      sizes.push(Number(node.positions));
      continue;
    }
    const given = isChosen ? Math.max(...[node.out].flat().map(Number)) + 1 : sizes[place];
    sizes.push(given ?? null);
  }
  const target = targetOf(file, flow.to);
  const wrong = misplaced(flow, kinds, target);
  if (wrong !== null) broken = Math.min(wrong, broken ?? wrong);
  const end = kinds.at(-1) ?? null;
  const isWhole = end !== null && end !== "none" && target.wants.includes(end);
  const isBroken = broken !== null || kinds[0] === null || target.what === null;
  return { flow, kinds, deaf, sizes, broken, target, state: isBroken ? "broken" : isWhole ? "whole" : "open" };
}

export const linesOf = (file: PatchFile): Line[] =>
  (file.flows ?? []).map((flow) => lineOf(file, flow));

/** How many lines cannot be used yet. */
export const unfinished = (file: PatchFile): number =>
  linesOf(file).filter(({ state }) => state !== "whole").length;

/** The parameters that a node uses, and where. */
export const boundIn = (node: PatchNode): { name: string; setting: Setting }[] =>
  placesOf(node).flatMap((setting) => {
    const name = paramIn(read(node, setting));
    return name === null ? [] : [{ name, setting }];
  });

/** What a line depends on: its source, other inputs, and parameters (`$name`). */
const readsOf = (flow: FlowFile): string[] => [
  ...(flow.from === undefined ? [] : [flow.from]),
  ...(flow.through ?? []).flatMap((node) => [
    ...operands(node),
    ...boundIn(node).map(({ name }) => `$${name}`),
  ]),
];

function dependsOn(file: PatchFile, name: string, goal: string): boolean {
  const seen = new Set<string>();
  const left = [name];
  while (left.length) {
    const next = left.pop() ?? "";
    if (next === goal) return true;
    if (seen.has(next)) continue;
    seen.add(next);
    for (const flow of file.flows ?? []) if (flow.to === next) left.push(...readsOf(flow));
  }
  return false;
}

/** What a line can read without going round in circles. */
export const canRead = (file: PatchFile, flow: FlowFile, name: string): boolean =>
  !dependsOn(file, name, flow.to);

/** Whether a line can go somewhere without going round in circles. */
export const canGo = (file: PatchFile, flow: FlowFile, to: string): boolean =>
  !readsOf(flow).some((name) => dependsOn(file, name, to));

/** The other inputs and signals that a line can calculate with. */
export const readable = (file: PatchFile, flow: FlowFile): string[] =>
  Object.entries({ ...file.inputs, ...file.signals })
    .filter(([name, plug]) => VALUES.includes(plugKind(plug)) && canRead(file, flow, name))
    .map(([name]) => name)
    .filter((name) => name !== flow.from);

/** A new node, as it first is. `hasTempo` if note values can be used. */
export function freshNode(
  name: NodeName,
  kind: Point,
  size: number | null,
  others: string[],
  hasTempo: boolean,
): PatchNode {
  const isCentred = kind === "bipolar";
  switch (name) {
    case "filter":
      return { node: name, type: "note" };
    case "split":
      return { node: name, below: 60 };
    case "transpose":
      return { node: name, semitones: 12 };
    case "chord":
      return { node: name, intervals: [0, 4, 7] };
    case "scale":
      return { node: name, root: 60, intervals: [0, 2, 4, 5, 7, 9, 11] };
    case "velocity":
      return { node: name, out: [0, 0.6] };
    case "arpeggiator":
      return { node: name, step: hasTempo ? "1/8" : "150ms" };
    case "delay":
      return { node: name, time: "300ms" };
    case "envelope":
      return { node: name, decay: "300ms", sustain: 0 };
    case "lfo":
      return { node: name, period: "1s" };
    case "range":
      return { node: name, out: isCentred ? [-0.5, 0.5] : [0, 0.5] };
    case "calc":
      return others[0] === undefined ? { node: "mul", with: 0.5 } : { node: "sum", with: others[0] };
    case "from_velocity":
    case "from_note":
    case "from_pitchbend":
    case "from_aftertouch":
      return { node: name };
    case "from_cc":
      return { node: name, cc: 1 };
    case "smooth":
      return { node: name, time: "50ms" };
    case "to_selector": {
      const positions = size ?? 4;
      return { node: name, positions, ...(kind === "on_off" ? { mode: "next" } : {}) };
    }
    case "to_cc":
      return { node: name, cc: 74, channel: 1 };
    case "to_note":
      return { node: name, note: 60, channel: 1 };
    case "set_channel":
    case "to_pitchbend":
    case "to_aftertouch":
    case "to_program":
      return { node: name, channel: 1 };
    case "to_duration":
      return { node: name, out: ["50ms", "1s"] };
    default:
      return { ...steps.fresh(name, kind === "none" || !kind ? "midi" : (kind as Kind), size ?? 8) };
  }
}

export interface Offer {
  name: NodeName;
  node: PatchNode;
  /** The line is then complete. */
  ends: boolean;
}

/** The nodes that can be put at a place of a line. */
export function offers(file: PatchFile, flow: FlowFile, place: number, hasTempo: boolean): Offer[] {
  const line = lineOf(file, flow);
  const kind = line.kinds[place] ?? null;
  if (kind === null) return [];
  const others = readable(file, flow);
  return NODES.flatMap((name) => {
    if (line.deaf[place] && MIDI.includes(kind as Carried) && USES_NOTES.includes(name)) return [];
    const node = freshNode(name, kind, line.sizes[place] ?? null, others, hasTempo);
    const through = [...(flow.through ?? [])];
    through.splice(place, 0, node);
    const next = lineOf(file, { ...flow, through });
    // What was wrong before stays so.
    const isRight = next.broken === null || (line.broken !== null && next.broken > place);
    if (!isRight) return [];
    // A duration only goes to a parameter, and MIDI does not.
    const made = next.kinds[place + 1];
    if (made === "duration" && !next.target.wants.includes("duration")) return [];
    const isLost = MIDI.includes(made as Carried) && !MIDI.includes(kind as Carried);
    if (isLost && !next.target.wants.includes("midi")) return [];
    // It would undo what a complete line has. But the messages of a keyboard have
    // no other way to give a value to an output: the line is then to finish.
    const isStart =
      next.state === "open" &&
      !MIDI.includes(made as Carried) &&
      line.kinds.slice(0, place + 1).every((kind) => MIDI.includes(kind as Carried));
    if (line.state === "whole" && next.state !== "whole" && !isStart) return [];
    return [{ name, node, ends: line.state !== "whole" && next.state === "whole" }];
  });
}

/** Where the lines that are not finished go during a trial. */
const APART = "trial";
/** What makes MIDI of a value, because an output takes nothing else. */
const toMidi = (kind: Kind): PatchNode[] => {
  if (kind === "midi") return [];
  if (kind === "selector") return [{ node: "to_program", channel: 1 }];
  return [{ node: "to_cc", cc: 1, channel: 1 }];
};

/** The lines that can be tried now, even if they are not finished: they then end
 * where they are. `places` says which ones of the patch they are. The others
 * come after them. */
export function playable(file: PatchFile): { file: PatchFile; places: number[] } | null {
  const signals = { ...file.signals };
  let left = linesOf(file).flatMap(({ flow, kinds, sizes, broken, state }, place) => {
    if (state === "whole") return [{ flow, place }];
    const end = broken ?? kinds.length - 1;
    const kind = kinds[end];
    if (!kind || kind === "none" || kind === "duration") return [];
    const through = (flow.through ?? []).slice(0, end);
    // `delay` and the arpeggiator cannot give a value.
    const isHeld = through.some(({ node }) => node === "delay" || node === "arpeggiator");
    if (isHeld && !MIDI.includes(kind)) return [];
    const to = `${APART}-${place}`;
    const type = kind === "note" ? "midi" : kind;
    signals[to] = type === "selector" ? { type, positions: sizes[end] ?? 2 } : type;
    return [{ flow: { ...flow, through, to }, place }];
  });
  // Nothing can read a signal to which nothing goes.
  for (let count = -1; count !== left.length; ) {
    count = left.length;
    const isThere = (name: string) =>
      name.startsWith("$") || !signals[name] || left.some(({ flow }) => flow.to === name);
    left = left.filter(({ flow }) => readsOf(flow).every(isThere));
  }
  if (!left.length) return null;
  const used = Object.entries(signals).filter(([name]) => left.some(({ flow }) => flow.to === name));
  // Nothing is calculated for a signal that goes nowhere.
  const isRead = (name: string) => left.some(({ flow }) => readsOf(flow).includes(name));
  const ends = used
    .filter(([name]) => !isRead(name))
    .map(([from, plug]) => ({ from, through: toMidi(plugKind(plug)), to: APART }));
  const outputs = ends.length ? { ...file.outputs, [APART]: "midi" as const } : file.outputs;
  return {
    file: {
      ...file,
      outputs,
      signals: Object.fromEntries(used),
      flows: [...left.map(({ flow }) => flow), ...ends],
    },
    places: left.map(({ place }) => place),
  };
}

/** The parameters that a control can move while playing. */
export const knobsOf = (file: PatchFile): string[] =>
  Object.entries(file.params ?? {})
    .filter(([name, { type }]) => {
      const isLive = ["unipolar", "bipolar", "on_off", "selector"].includes(type);
      return isLive && !file.flows?.some(({ to }) => to === `$${name}`);
    })
    .map(([name]) => name);
