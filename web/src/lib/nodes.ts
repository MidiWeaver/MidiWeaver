/** What a control becomes once it has gone through its nodes (`through`). */
import type { Input, Kind, NodeFile } from "./config";

/** A value, and how many positions there are if it is one of them. */
export interface Given {
  kind: Kind;
  value: number;
  size: number;
}

/** The six calculations are shown as one step. */
export const STEPS = [
  "invert",
  "range",
  "curve",
  "abs",
  "to_on_off",
  "to_selector",
  "zones",
  "steps",
  "map",
  "calc",
] as const;
export type Step = (typeof STEPS)[number];
export const CALCULATIONS = ["sum", "diff", "mul", "avg", "min", "max"] as const;
export type Calculation = (typeof CALCULATIONS)[number];

export const isCalculation = (name: string): name is Calculation =>
  (CALCULATIONS as readonly string[]).includes(name);

/** `null` for a node that this page does not know. */
export const stepOf = (node: NodeFile): Step | null =>
  isCalculation(node.node)
    ? "calc"
    : ((STEPS as readonly string[]).includes(node.node) ? (node.node as Step) : null);

const NUMBERS: Kind[] = ["on_off", "unipolar", "bipolar"];

/** The types that a step can receive. */
export function takes(node: NodeFile): Kind[] {
  switch (stepOf(node)) {
    case "invert":
      return ["on_off", "unipolar", "bipolar", "selector"];
    case "to_selector":
      return node.mode === "next" ? ["on_off"] : ["unipolar", "bipolar"];
    case "abs":
    case "zones":
    case "steps":
    case "to_on_off":
      return ["unipolar", "bipolar"];
    case "map":
      return typeof node.in?.[0] === "boolean" ? ["on_off"] : ["selector"];
    default:
      return NUMBERS;
  }
}

/** The type of what `map` or `zones` give. */
export function resultKind(node: NodeFile): Kind {
  if (typeof node.out?.[0] === "boolean") return "on_off";
  return node.as ?? "selector";
}

/** What comes out of a step that receives `kind`. */
export function gives(node: NodeFile, kind: Kind): Kind {
  switch (stepOf(node)) {
    case "map":
    case "zones":
      return resultKind(node);
    case "invert":
    case "steps":
      return kind;
    case "to_on_off":
      return "on_off";
    case "to_selector":
      return "selector";
    case "abs":
      return "unipolar";
    case "curve":
      if (node.as) return node.as;
  }
  return kind === "bipolar" ? "bipolar" : "unipolar";
}

/** The type after all the steps. A step that does not fit is left out. */
export const result = (nodes: NodeFile[], kind: Kind): Kind =>
  nodes.reduce((now, node) => (takes(node).includes(now) ? gives(node, now) : now), kind);

/** Whether a step cannot receive what comes before it. */
export function isBroken(nodes: NodeFile[], kind: Kind): boolean {
  let now = kind;
  return nodes.some((node) => {
    const fits = takes(node).includes(now);
    if (fits) now = gives(node, now);
    return !fits;
  });
}

const numbers = (list: (number | boolean)[] | undefined) => (list ?? []).map(Number);

function curve(node: NodeFile, value: number): number {
  const [at, out] = [numbers(node.in), numbers(node.out)];
  const after = at.findIndex((x) => x >= value);
  if (after === 0) return out[0] ?? 0;
  if (after < 0) return out.at(-1) ?? 0;
  const [x0 = 0, x1 = 1] = [at[after - 1], at[after]];
  const [y0 = 0, y1 = 0] = [out[after - 1], out[after]];
  return y0 + ((y1 - y0) * (value - x0)) / (x1 - x0);
}

function calculate(node: NodeFile, value: number): number {
  const all = [node.with ?? 0].flat();
  switch (node.node) {
    case "sum":
      return all.reduce((sum, x) => sum + x, value);
    case "diff":
      return all.reduce((rest, x) => rest - x, value);
    case "mul":
      return all.reduce((product, x) => product * x, value);
    case "avg":
      return all.reduce((sum, x) => sum + x, value) / (all.length + 1);
    case "min":
      return Math.min(value, ...all);
    default:
      return Math.max(value, ...all);
  }
}

/** What `to_on_off` uses when nothing is written. */
export const THRESHOLD = 0.5;
export const MARGIN = 0.02;

/** The place of a value when its travel is divided into `count` equal parts. */
function part(kind: Kind, value: number, count: number): number {
  const place = kind === "bipolar" ? (value + 1) / 2 : value;
  return Math.min(count - 1, Math.max(0, Math.floor(place * count)));
}

/** What a step makes of a value. `null` if it gives nothing. */
function through(node: NodeFile, { kind, value, size }: Given): Given | null {
  const to = gives(node, kind);
  const out = numbers(node.out);
  const highest = to === "selector" ? Math.max(...out, 0) + 1 : size;
  switch (stepOf(node)) {
    case "invert": {
      const others = { unipolar: 1 - value, on_off: 1 - value, bipolar: -value };
      const turned = kind === "selector" || kind === "midi" ? size - 1 - value : others[kind];
      return { kind: to, value: turned, size };
    }
    case "range": {
      const [low = 0, high = 1] = out;
      const both = value < 0 ? -value * low : value * high;
      return { kind: to, value: kind === "bipolar" ? both : low + (high - low) * value, size };
    }
    case "curve":
      return { kind: to, value: curve(node, value), size };
    case "abs":
      return { kind: to, value: Math.abs(value), size };
    case "to_on_off":
      return { kind: to, value: Number(value >= (node.threshold ?? THRESHOLD)), size };
    case "to_selector": {
      const count = node.positions ?? 2;
      return { kind: to, value: part(kind, value, count), size: count };
    }
    case "steps": {
      const count = node.count ?? 2;
      const place = part(kind, value, count) / (count - 1);
      return { kind: to, value: kind === "bipolar" ? place * 2 - 1 : place, size };
    }
    case "zones": {
      const zone = (node.at ?? []).filter((border) => border <= value).length;
      return { kind: to, value: out[zone] ?? 0, size: highest };
    }
    case "map": {
      const found = out[numbers(node.in).indexOf(value)];
      return found === undefined ? null : { kind: to, value: found, size: highest };
    }
    default:
      return { kind: to, value: calculate(node, value), size };
  }
}

export interface Passed {
  node: NodeFile;
  /** What it receives. */
  from: Given;
  /** What it gives. `null` for nothing. */
  to: Given | null;
  fits: boolean;
}

/** A value on its way through all the steps. */
export function chain(nodes: NodeFile[], first: Given): Passed[] {
  let now: Given = first;
  let silent = false;
  return nodes.map((node) => {
    const from = now;
    const fits = takes(node).includes(from.kind);
    if (!fits) return { node, from, to: null, fits };
    const to = silent ? null : through(node, from);
    // The types go on, even without a value.
    now = to ?? { ...from, kind: gives(node, from.kind) };
    silent ||= to === null;
    return { node, from, to, fits };
  });
}

/** How many positions a selector is read with: a `map` that comes first decides. */
export function readSize(input: Input, names: number): number {
  const map = input.through?.find((node) => node.node === "map");
  if (map?.in?.length) return Math.max(...numbers(map.in)) + 1;
  return names || 8;
}

const round = (value: number) => Number(value.toFixed(3));

/** A new step, as it first looks. `kind` and `size` are what it receives. */
export function fresh(step: Step, kind: Kind, size: number): NodeFile {
  switch (step) {
    case "range":
      return { node: "range", out: [kind === "bipolar" ? -0.5 : 0.2, 1] };
    case "curve": {
      const start = kind === "bipolar" ? -1 : 0;
      return bent(start, 0.2);
    }
    case "zones":
      return { node: "zones", at: [kind === "bipolar" ? 0 : 0.5], out: [false, true] };
    case "map":
      if (kind === "on_off") return { node: "map", in: [false, true], out: [0, 1] };
      return { node: "map", in: places(size), out: places(size) };
    case "steps":
      return { node: "steps", count: 5 };
    case "to_selector":
      return { node: "to_selector", positions: 4 };
    case "calc":
      return { node: "mul", with: 0.5 };
    default:
      return { node: step };
  }
}

const places = (size: number) => Array.from({ length: Math.min(size, 128) }, (_, place) => place);

/** The shapes that a curve can be given: how far it is in the middle. */
export const BENDS = [0.5, 0.2, 0.8] as const;

/** A curve that starts slowly, or fast. That of a centred knob is the same on
 * both sides. */
export function bent(start: number, middle: number): NodeFile {
  return start < 0
    ? { node: "curve", in: [-1, -0.5, 0, 0.5, 1], out: [-1, -middle, 0, middle, 1] }
    : { node: "curve", in: [0, 0.5, 1], out: [0, middle, 1] };
}

/** The bend of a curve made by [`bent`]. `null` for any other one. */
export function bendOf(node: NodeFile): number | null {
  const start = Number(node.in?.[0] ?? 0);
  const same = (bend: number) => {
    const { in: at, out } = bent(start, bend);
    return `${at}` === `${node.in}` && `${out}` === `${node.out}` && !node.as;
  };
  return BENDS.find(same) ?? null;
}

/** The same results, as another type. */
export function retyped(node: NodeFile, kind: Kind): NodeFile {
  const { as: _, ...rest } = node;
  const last = Math.max((node.out?.length ?? 1) - 1, 1);
  const out = (node.out ?? []).map((_, place) => {
    if (kind === "on_off") return place % 2 === 1;
    return kind === "selector" ? place : round(place / last);
  });
  return kind === "unipolar" || kind === "bipolar" ? { ...rest, out, as: kind } : { ...rest, out };
}

/** One more zone, at the end. */
export function split(node: NodeFile): NodeFile {
  const at = node.at ?? [];
  const out = node.out ?? [];
  const last = out.at(-1);
  const kind = resultKind(node);
  const next =
    typeof last === "boolean" ? !last : kind === "selector" ? Math.max(...numbers(out)) + 1 : 1;
  return { ...node, at: [...at, round(((at.at(-1) ?? 0) + 1) / 2)], out: [...out, next] };
}

/** Without the last zone. */
export const join = (node: NodeFile): NodeFile => ({
  ...node,
  at: node.at?.slice(0, -1),
  out: node.out?.slice(0, -1),
});
