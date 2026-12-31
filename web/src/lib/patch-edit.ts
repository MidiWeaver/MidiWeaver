/** The changes that the page of the patches makes. Each function is given a copy
 * of the files, and changes it. */
import {
  type Config,
  type FlowFile,
  type Kind,
  type ParamFile,
  type ParamKind,
  type PatchFile,
  type PatchNode,
  type PlugTable,
  type RouteFile,
} from "./config";
import { type Doc, aboutPatch, patchesOf, pathOf, routesOf } from "./doc";
import { boundIn, linesOf, operands, plugKind } from "./patch";
import {
  type Setting,
  fitsSetting,
  hasRhythm,
  isValid,
  onceKind,
  paramIn,
  parseTime,
  read,
  seconds,
  write,
} from "./settings";

export type PlugSide = "inputs" | "outputs";

const nodesOf = (file: PatchFile) => (file.flows ?? []).flatMap(({ through }) => through ?? []);

/** The routes that use a patch, with their scene. */
export const routesUsing = (doc: Doc, patch: string) =>
  routesOf(doc["setup.toml"]).flatMap(({ scene, routes }) =>
    routes.filter(({ use }) => use === patch).map((route) => ({ scene, route })),
  );

/** Without what is empty, except what every patch must have, and in the order in
 * which one reads it. */
function clean(file: PatchFile) {
  for (const key of ["inputs", "params", "signals"] as const) {
    if (file[key] && !Object.keys(file[key]).length) delete file[key];
  }
  file.flows = file.flows?.map(({ name, from, through, to }) => ({
    ...(name === undefined ? {} : { name }),
    ...(from === undefined ? {} : { from }),
    ...(through?.length ? { through } : {}),
    to,
  }));
  if (!file.flows) return;
  const { inputs, outputs, params, signals, flows, ...rest } = file;
  const sections = Object.entries({ inputs, outputs, params, signals, flows });
  for (const key of Object.keys(file) as (keyof PatchFile)[]) delete file[key];
  Object.assign(file, rest, Object.fromEntries(sections.filter(([, section]) => section)));
}

/** Makes what is declared follow what the lines do. */
export function settle(file: PatchFile) {
  for (let turn = 0; turn < 8; turn++) {
    const before = JSON.stringify(file);
    for (const [name, signal] of Object.entries(file.signals ?? {})) {
      const setters = linesOf(file).filter(({ flow }) => flow.to === name);
      const reads = (file.flows ?? []).some(
        ({ from, through = [] }) => from === name || through.some((n) => operands(n).includes(name)),
      );
      if (!setters.length && !reads) delete file.signals?.[name];
      const known = setters.filter(({ broken }) => broken === null);
      const ends = known.map(({ kinds, sizes }) => ({ kind: kinds.at(-1), size: sizes.at(-1) }));
      const [first] = ends;
      if (!first?.kind || !file.signals?.[name]) continue;
      const fits = known.some(({ state }) => state === "whole");
      const kind = fits ? plugKind(signal) : first.kind === "note" ? "midi" : first.kind;
      if (kind === "none" || kind === "duration") continue;
      if (kind === "selector") {
        const positions = Math.max(2, ...ends.map(({ size }) => size ?? 0));
        file.signals[name] = { type: kind, positions };
      } else if (kind !== plugKind(signal)) file.signals[name] = kind;
    }
    if (JSON.stringify(file) === before) break;
  }
  clean(file);
}

/** The inputs, outputs and signals have different names. */
const plugNames = (file: PatchFile) => [
  ...Object.keys(file.inputs ?? {}),
  ...Object.keys(file.outputs ?? {}),
  ...Object.keys(file.signals ?? {}),
];
export const isPlugFree = (file: PatchFile, name: string) => !plugNames(file).includes(name);
export const isParamFree = (file: PatchFile, name: string) =>
  !Object.hasOwn(file.params ?? {}, name);

function free(base: string, isFree: (name: string) => boolean): string {
  let name = base;
  for (let count = 2; !isFree(name); count++) name = `${base}_${count}`;
  return name;
}

const FIRST_NAMES: Record<Kind, string> = {
  midi: "keys",
  unipolar: "knob",
  bipolar: "bend",
  on_off: "button",
  selector: "choice",
};

/** Adds an input, and returns its name. A route that already uses the patch
 * does not have it: it must do without. */
export function addInput(file: PatchFile, kind: Kind, isOptional: boolean): string {
  const name = free(FIRST_NAMES[kind], (name) => isPlugFree(file, name));
  const table: PlugTable = { type: kind };
  if (kind === "selector") table.positions = 8;
  if (isOptional) table.optional = true;
  file.inputs = { ...file.inputs, [name]: Object.keys(table).length > 1 ? table : kind };
  return name;
}

export function addOutput(file: PatchFile, isOptional: boolean): string {
  const name = free("out", (name) => isPlugFree(file, name));
  file.outputs = { ...file.outputs, [name]: isOptional ? { type: "midi", optional: true } : "midi" };
  return name;
}

/** Declares a signal, whose type follows the lines that go there. */
export function addSignal(file: PatchFile, kind: Kind = "unipolar"): string {
  const name = free("signal", (name) => isPlugFree(file, name));
  file.signals = { ...file.signals, [name]: kind };
  return name;
}

/** Changes a declaration, in its short form if it only has a type. */
export function setPlug(file: PatchFile, side: PlugSide, name: string, change: Partial<PlugTable>) {
  const plugs = file[side];
  const old = plugs?.[name];
  if (!plugs || !old) return;
  const table: PlugTable = { ...(typeof old === "string" ? { type: old } : old), ...change };
  if (!table.optional) delete table.optional;
  if (table.type === "selector") table.positions ??= 8;
  else {
    delete table.positions;
    delete table.names;
  }
  if (table.names && table.positions !== undefined) {
    table.names = Array.from({ length: table.positions }, (_, at) => table.names?.[at] || `${at}`);
  } else delete table.names;
  plugs[name] = Object.keys(table).length > 1 ? table : table.type;
}

export function addLine(file: PatchFile, flow: FlowFile): number {
  file.flows = [...(file.flows ?? []), flow];
  return file.flows.length - 1;
}

/** Takes out the lines that go with something, then all that they were alone to
 * give to the others. */
function dropLines(file: PatchFile, goes: (flow: FlowFile) => boolean) {
  const before = file.flows ?? [];
  file.flows = before.filter((flow) => !goes(flow));
  const lost = before.filter(goes).map(({ to }) => to);
  for (const name of lost) {
    if (file.signals?.[name] && !file.flows.some(({ to }) => to === name)) forget(file, name);
  }
}

/** Nothing reads this input or signal any more. */
function forget(file: PatchFile, name: string) {
  delete file.inputs?.[name];
  delete file.signals?.[name];
  for (const flow of file.flows ?? []) {
    flow.through = flow.through?.flatMap((node) => {
      if (!operands(node).includes(name)) return [node];
      if (node.node === "to_program") {
        const { bank: _, ...rest } = node;
        return [rest as PatchNode];
      }
      const left = [node.with].flat().filter((other) => other !== name);
      if (!left.length) return [];
      return [{ ...node, with: Array.isArray(node.with) ? left : left[0] }];
    });
  }
  dropLines(file, ({ from }) => from === name);
}

const usedParams = (file: PatchFile) =>
  new Set(nodesOf(file).flatMap((node) => boundIn(node).map(({ name }) => name)));

/** Makes a change, then takes out the parameters that nothing uses any more,
 * with the lines that set them. */
function without(file: PatchFile, make: () => void) {
  const before = usedParams(file);
  make();
  for (const name of before) {
    if (usedParams(file).has(name)) continue;
    delete file.params?.[name];
    dropLines(file, ({ to }) => to === `$${name}`);
  }
}

export function dropLine(file: PatchFile, place: number) {
  const gone = file.flows?.[place];
  without(file, () => dropLines(file, (flow) => flow === gone));
}

export function dropPlug(file: PatchFile, side: PlugSide, name: string) {
  without(file, () => {
    if (side === "inputs") return forget(file, name);
    dropLines(file, ({ to }) => to === name);
    delete file.outputs?.[name];
  });
}

const renamedKey = <T>(all: Record<string, T> | undefined, from: string, to: string) =>
  all && Object.fromEntries(Object.entries(all).map(([key, item]) => [key === from ? to : key, item]));

/** Gives another name to an input, an output or a signal, here and in the
 * routes. */
export function renamePlug(doc: Doc, patch: string, from: string, to: string) {
  const file = doc[pathOf(patch)];
  if (!file) return;
  for (const side of ["inputs", "outputs", "signals"] as const) {
    if (!file[side] || !Object.hasOwn(file[side], from)) continue;
    file[side] = renamedKey(file[side], from, to);
    if (side === "signals") continue;
    for (const { route } of routesUsing(doc, patch)) {
      if (route[side]) route[side] = renamedKey(route[side], from, to);
    }
  }
  for (const flow of file.flows ?? []) {
    if (flow.from === from) flow.from = to;
    if (flow.to === from) flow.to = to;
    for (const node of flow.through ?? []) {
      if (!operands(node).includes(from)) continue;
      if (node.node === "to_program") node.bank = { ...(node.bank as object), from: to };
      else if (Array.isArray(node.with)) node.with = node.with.map((n) => (n === from ? to : n));
      else node.with = to;
    }
  }
}

export function renameParam(doc: Doc, patch: string, from: string, to: string) {
  const file = doc[pathOf(patch)];
  if (!file) return;
  file.params = renamedKey(file.params, from, to);
  for (const flow of file.flows ?? []) {
    if (flow.to === `$${from}`) flow.to = `$${to}`;
    for (const node of flow.through ?? []) {
      for (const { name, setting } of boundIn(node)) if (name === from) write(node, setting, `$${to}`);
    }
  }
  for (const { route } of routesUsing(doc, patch)) {
    if (route.params) route.params = renamedKey(route.params, from, to);
  }
}

/** How a setting can follow something. */
export type Way = "live" | "travel" | "once";
export const waysOf = (setting: Setting): Way[] => {
  if (setting.fixed) return [];
  if (setting.amount === "duration") return ["live", "travel", "once"];
  const isOnce = onceKind(setting) && !["share", "number", "switch"].includes(setting.amount);
  return isOnce ? ["live", "once"] : ["live"];
};

const distinct = <T>(all: T[]): T[] => {
  const seen = new Set<string>();
  return all.filter((item) => {
    const text = JSON.stringify(item);
    return !seen.has(text) && seen.add(text);
  });
};

/** What a button first chooses between, with the value of now among it. */
function choicesFor(setting: Setting, value: unknown): unknown[] {
  const { amount, words, min, max } = setting;
  const near = (...steps: number[]) => {
    const all = distinct(steps.map((step) => Math.min(max, Math.max(min, Number(value) + step))));
    return all.length > 1 ? all : [min, max];
  };
  switch (amount) {
    case "word":
      return words ?? [];
    case "switch":
      return [false, true];
    case "duration": {
      const time = parseTime(value);
      if (time?.unit === "note") return distinct(["1/4", "1/8", "1/16", value]);
      const length = time ? seconds(time) : 0;
      if (!length) return ["0ms", "100ms", "500ms"];
      return [length / 2, length, length * 2].map((s, at) =>
        at === 1 ? value : `${Number((s * 1000).toPrecision(3))}ms`,
      );
    }
    case "intervals":
      return distinct([value, [0, 3, 7], [0, 4, 7], [0, 7]]);
    case "semitones":
      return near(-12, 0, 12);
    case "note":
      return near(0, 12, 24);
    case "bank": {
      const number = Array.isArray(value) ? value[0] * 128 + value[1] : Number(value);
      return [0, 1, 2].map((step) => bankPair(Math.min(number, max - 2) + step));
    }
    default:
      return near(0, 1, 2);
  }
}

/** A bank as most manuals give it: MSB, then LSB. */
export const bankPair = (bank: unknown): [number, number] => {
  if (Array.isArray(bank)) return [Number(bank[0]), Number(bank[1])];
  return [Math.floor(Number(bank) / 128), Number(bank) % 128];
};

const LIVE: Partial<Record<Setting["amount"], ParamKind>> = {
  share: "unipolar",
  switch: "on_off",
};

/** The type of the control for a setting, and its value at rest. */
export function liveParam(setting: Setting, value: unknown): ParamFile {
  const kind = LIVE[setting.amount];
  if (kind) return { type: kind, default: value };
  if (setting.amount === "number") {
    const number = Number(value);
    if (number >= 0 && number <= 1) return { type: "unipolar", default: number };
    if (number >= -1 && number < 0) return { type: "bipolar", default: number };
  }
  const options = choicesFor(setting, value);
  const isValue = (option: unknown) => JSON.stringify(option) === JSON.stringify(value);
  const at = options.findIndex(isValue);
  return { type: "selector", options, default: Math.max(0, at) };
}

/** Puts a parameter in the place of a value, and returns its name. */
export function bind(file: PatchFile, node: PatchNode, setting: Setting, way: Way, isOptional = true) {
  const value = read(node, setting);
  const name = free(setting.at === undefined ? setting.key : FIRST_LAST[setting.at] ?? "value", (name) =>
    isParamFree(file, name),
  );
  const kind = onceKind(setting) ?? "unipolar";
  const param = way === "live" ? liveParam(setting, value) : { type: kind, default: value };
  file.params = { ...file.params, [name]: param };
  write(node, setting, `$${name}`);
  if (way === "travel") {
    const from = addInput(file, "unipolar", isOptional);
    const time = parseTime(value);
    const middle = (time && time.unit !== "note" && seconds(time)) || 0.25;
    const out = [middle / 5, middle * 5].map((s) => `${Number((s * 1000).toPrecision(2))}ms`);
    addLine(file, { from, through: [{ node: "to_duration", out }], to: `$${name}` });
  }
  return name;
}
const FIRST_LAST = ["lowest", "highest"];

/** The parameters that can take the place of a value. */
export const paramsFor = (file: PatchFile, flow: FlowFile, setting: Setting): string[] =>
  Object.entries(file.params ?? {})
    .filter(([name, param]) => fitsSetting(param, setting) && flow.to !== `$${name}`)
    .map(([name]) => name);

/** The value of a parameter when nothing moves it. */
export function restOf(param: ParamFile): unknown {
  return param.type === "selector" ? param.options?.[Number(param.default ?? 0)] : param.default;
}

const REST: Partial<Record<Setting["amount"], unknown>> = {
  channel: 1,
  note: 60,
  cc: 1,
  semitones: 0,
  intervals: [0],
  duration: "100ms",
};

/** Puts a value back. A parameter that nothing uses goes away. */
export function release(file: PatchFile, node: PatchNode, setting: Setting) {
  const name = paramIn(read(node, setting));
  const param = name === null ? undefined : file.params?.[name];
  const value = (param && restOf(param)) ?? setting.usual ?? REST[setting.amount] ?? 0;
  without(file, () => write(node, setting, value));
}

/** Puts back a value everywhere it was, instead of a parameter. */
export function dropParam(file: PatchFile, name: string) {
  for (const node of nodesOf(file)) {
    for (const bound of boundIn(node)) if (bound.name === name) release(file, node, bound.setting);
  }
  // Nothing used it.
  delete file.params?.[name];
  dropLines(file, ({ to }) => to === `$${name}`);
}

/** The settings that a parameter takes the place of: a line, a node of it. */
export const usesOfParam = (file: PatchFile, name: string) =>
  (file.flows ?? []).flatMap((flow, line) =>
    (flow.through ?? []).flatMap((node, place) =>
      boundIn(node).flatMap((bound) =>
        bound.name === name ? [{ flow, line, node, place, setting: bound.setting }] : [],
      ),
    ),
  );

/** One more choice, after the others. */
export function nextOption(setting: Setting, options: unknown[]): unknown {
  const last = options.at(-1);
  const has = (value: unknown) =>
    options.some((option) => JSON.stringify(option) === JSON.stringify(value));
  if (setting.words) return setting.words.find((word) => !has(word)) ?? last;
  if (typeof last !== "number") return last;
  const step = setting.amount === "semitones" || setting.amount === "note" ? 12 : 1;
  const next = setting.amount === "share" || setting.amount === "number" ? last : last + step;
  return isValid(setting, next) ? next : last;
}

export function putNode(file: PatchFile, line: number, place: number, node: PatchNode) {
  const flow = file.flows?.[line];
  if (!flow) return;
  flow.through = [...(flow.through ?? [])];
  flow.through.splice(place, 0, node);
}

export function dropNode(file: PatchFile, line: number, place: number) {
  without(file, () => file.flows?.[line]?.through?.splice(place, 1));
}

export function moveNode(file: PatchFile, line: number, place: number, by: number) {
  const through = file.flows?.[line]?.through;
  if (through) through.splice(place + by, 0, ...through.splice(place, 1));
}

/** Turns the rhythm of an arpeggiator on, or off. */
export function setRhythm(file: PatchFile, node: PatchNode, on: boolean) {
  if (on === hasRhythm(node)) return;
  if (on) [node.hits, node.steps] = [3, 8];
  else without(file, () => ["hits", "steps", "offset"].forEach((key) => delete node[key]));
}

/** Routes that say `from` or `to` for the only input or output of a patch must
 * name it when there are several, and forget what is no longer there. */
export function followPatch(doc: Doc, patch: string, before: PatchFile) {
  const file = doc[pathOf(patch)];
  if (!file) return;
  for (const { route } of routesUsing(doc, patch)) {
    for (const [side, alone] of [
      ["inputs", "from"],
      ["outputs", "to"],
    ] as const) {
      const [was, now] = [before[side] ?? {}, file[side] ?? {}].map((plugs) => Object.keys(plugs));
      const names = route[alone];
      if (names !== undefined && was?.length === 1 && now?.length !== 1) {
        delete route[alone];
        const [only = ""] = was;
        if (now?.includes(only)) route[side] = { [only]: names };
      }
      const all = route[side];
      for (const name of Object.keys(all ?? {})) if (!now?.includes(name)) delete all?.[name];
      if (all && !Object.keys(all).length) delete route[side];
    }
    dropGone(route, file);
  }
}

function dropGone(route: RouteFile, file: PatchFile) {
  for (const name of Object.keys(route.params ?? {})) {
    if (!file.params?.[name]) delete route.params?.[name];
  }
  if (route.params && !Object.keys(route.params).length) delete route.params;
}

export const isPatchFree = (doc: Doc, name: string, config: Config) =>
  !patchesOf(doc).includes(name) && !aboutPatch(doc, name, config);

export const freePatch = (doc: Doc, base: string, config: Config) =>
  free(base, (name) => isPatchFree(doc, name, config));

export function renamePatch(doc: Doc, from: string, to: string) {
  const file = doc[pathOf(from)];
  if (!file) return;
  for (const { route } of routesUsing(doc, from)) route.use = to;
  delete doc[pathOf(from)];
  doc[pathOf(to)] = file;
}

/** Deletes a patch, with the routes that use it. */
export function dropPatch(doc: Doc, patch: string) {
  delete doc[pathOf(patch)];
  const setup = doc["setup.toml"];
  for (const place of [setup, ...Object.values(setup.scenes ?? {})]) {
    if (!place.routes) continue;
    place.routes = place.routes.filter(({ use }) => use !== patch);
    if (!place.routes.length) delete place.routes;
  }
}

/** The new positions of a parameter. */
export function setOptions(param: ParamFile, options: unknown[], names?: string[]) {
  param.options = options;
  if (names) param.names = names;
  else delete param.names;
  param.default = Math.min(Number(param.default ?? 0), options.length - 1);
}

