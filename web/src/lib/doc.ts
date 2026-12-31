/** The files of a draft, and the changes that the page of the devices makes.
 *
 * Every change is a function that is given a copy of the files. A name is used
 * in several places: all of them follow. */
import {
  type Config,
  type Hardware,
  type Input,
  type Kind,
  type Names,
  type Output,
  type ParamFile,
  type Patch,
  type PatchFile,
  type PatchPath,
  type Plug,
  type PlugFile,
  type Reads,
  type RouteFile,
  type Setup,
  list,
} from "./config";
import { isBroken, result } from "./nodes";

export interface Doc {
  "hardware.toml": Hardware;
  "setup.toml": Setup;
  [patch: PatchPath]: PatchFile;
}

export const pathOf = (patch: string): PatchPath => `patches/${patch}.toml`;

/** The names of the patches of the draft. */
export const patchesOf = (doc: Doc): string[] =>
  Object.keys(doc).flatMap((file) => /^patches\/(.+)\.toml$/.exec(file)?.[1] ?? []);

const plugOf = (plug: PlugFile): Plug => ({
  type: typeof plug === "string" ? plug : plug.type,
  optional: typeof plug !== "string" && plug.optional === true,
  positions: typeof plug === "string" ? null : (plug.positions ?? null),
});
const plugsOf = (plugs: Record<string, PlugFile> = {}) =>
  Object.fromEntries(Object.entries(plugs).map(([name, plug]) => [name, plugOf(plug)]));

/** The control that a parameter can follow. */
export const followed = ({ type }: ParamFile): Kind | null =>
  type === "unipolar" || type === "bipolar" || type === "on_off" || type === "selector" ? type : null;

/** What the routes see of a patch: as it is in the draft, or of the system. */
export function aboutPatch(doc: Doc, patch: string, config: Config): Patch | undefined {
  const file = doc[pathOf(patch)];
  if (!file) return config.patches[patch]?.system ? config.patches[patch] : undefined;
  const params = Object.entries(file.params ?? {});
  return {
    system: false,
    about: config.patches[patch]?.about ?? null,
    inputs: plugsOf(file.inputs),
    outputs: plugsOf(file.outputs),
    params: Object.fromEntries(params.map(([name, param]) => [name, followed(param)])),
  };
}

export type Side = "inputs" | "outputs";

export const isDevice = (input: Output) => input.type === "midi" || input.type === "midi_din";
export const isWired = (input: Input) => !isDevice(input) && input.source === undefined;
/** An encoder, wired or not: it sends clicks, not a position. */
export const turns = (input: Input) => input.type === "encoder" || input.right !== undefined;

/** How each control can be read, the usual way first. */
const READS: Record<string, Reads[]> = {
  cc: ["unipolar", "bipolar", "on_off", "selector"],
  note: ["on_off", "unipolar"],
  pitchbend: ["bipolar", "unipolar", "selector"],
  aftertouch: ["unipolar", "on_off", "selector"],
  program: ["selector"],
  adc: ["unipolar", "selector"],
  switch: ["on_off"],
  encoder: ["unipolar", "bipolar", "selector"],
};

export const readings = (input: Input): Reads[] =>
  (turns(input) ? READS.encoder : READS[input.type]) ?? [];

/** What a CC means by itself. `null` if it cannot be a control without `as`.
 * `docs/reference/midi-messages.md` holds the same table. */
export function ccReads(cc: number): Reads | null {
  if (cc === 0 || cc === 32) return "selector";
  if (cc === 8 || cc === 10) return "bipolar";
  if ((cc >= 64 && cc <= 69) || cc === 122) return "on_off";
  if (cc === 84 || (cc >= 96 && cc <= 101) || cc >= 120) return null;
  return "unipolar";
}

/** How a control is read, before its nodes. */
export function reads(input: Input): Reads {
  if (input.as) return input.as;
  if (input.type === "cc") return ccReads(input.cc ?? 1) ?? "unipolar";
  return READS[input.type]?.[0] ?? "unipolar";
}

/** Reads a control in another way. What is usual is not written. */
export function readAs(input: Input, as: Reads) {
  delete input.as;
  if (reads(input) !== as) input.as = as;
  tidy(input);
}

/** What a control gives in the end, or a device. */
export const kindOf = (input: Input): Kind =>
  isDevice(input) ? "midi" : result(input.through ?? [], reads(input));

export const hasBrokenStep = (input: Input) => isBroken(input.through ?? [], reads(input));

/** Only a knob, read from one end to the other, can wait for the value in use. */
export function canWait(input: Input): boolean {
  const smooth = (kind: Kind) => kind === "unipolar" || kind === "bipolar";
  const isKnob = (input.type === "cc" || input.type === "adc") && !turns(input);
  return isKnob && smooth(reads(input)) && smooth(kindOf(input));
}
export const canToggle = (input: Input) => !turns(input) && kindOf(input) === "on_off";

/** Takes out the settings that no longer apply to what a control has become:
 * the file refuses them. */
export function tidy(input: Input) {
  if (!canWait(input)) delete input.pickup;
  if (!canToggle(input)) delete input.toggle;
  if (input.as !== "unipolar") delete input.release;
  if (reads(input) === "selector") delete input.steps;
  if (!input.through?.length) delete input.through;
}

/** The only automatic conversion is from a switch to a value. */
export const fits = (from: Kind, to: Kind) =>
  from === to || (from === "on_off" && to === "unipolar");

/** Somewhere a name is used. */
export interface Use {
  /** `null` for every scene. */
  scene: string | null;
  what: "route" | "send" | "scene" | "choice" | "group" | "tempo" | "clock" | "play" | "panic" | "live";
  /** Of a route. */
  patch?: string;
  /** The input, the output or the parameter of the patch; the group; or the
   * scene that is started. */
  at?: string;
  needs: Kind;
  /** The route cannot stay without it. */
  holds?: boolean;
}

export const routesOf = (setup: Setup): { scene: string | null; routes: RouteFile[] }[] => [
  { scene: null, routes: setup.routes ?? [] },
  ...Object.entries(setup.scenes ?? {}).map(([scene, { routes }]) => ({
    scene,
    routes: routes ?? [],
  })),
];

const parameters = (doc: Doc, use: string) => doc[pathOf(use)]?.params;

/** Everything that uses an input, a group of buttons or an output. */
export function usesOf(doc: Doc, name: string, side: Side, config: Config): Use[] {
  const setup = doc["setup.toml"];
  const uses: Use[] = [];
  for (const { scene, routes } of routesOf(setup)) {
    for (const route of routes) {
      const patch = route.use ?? "thru";
      const about = aboutPatch(doc, patch, config);
      const plugs = about?.[side] ?? {};
      const [only] = Object.keys(plugs);
      const alone = side === "inputs" ? route.from : route.to;
      const all: [string, Names][] = Object.entries(route[side] ?? {});
      if (alone !== undefined) all.push([only ?? "", alone]);
      for (const [at, names] of all) {
        if (!list(names).includes(name)) continue;
        const plug = plugs[at];
        const holds = list(names).length === 1 && !plug?.optional;
        uses.push({ scene, what: "route", patch, at, needs: plug?.type ?? "midi", holds });
      }
      if (side === "outputs") continue;
      for (const [at, value] of Object.entries(route.params ?? {})) {
        const needs = about?.params[at];
        if (value !== name || !needs) continue;
        const parameter = parameters(doc, patch)?.[at];
        const holds = parameter !== undefined && parameter.default === undefined;
        uses.push({ scene, what: "route", patch, at, needs, holds });
      }
    }
  }
  const { clock } = setup;
  if (side === "outputs") {
    const sends = [
      { scene: null, send: setup.send },
      ...Object.entries(setup.scenes ?? {}).map(([scene, { send }]) => ({ scene, send })),
    ];
    for (const { scene, send } of sends) {
      for (const block of send ?? []) {
        if (list(block.to).includes(name)) uses.push({ scene, what: "send", needs: "midi" });
      }
    }
    if (list(clock?.to).includes(name)) uses.push({ scene: null, what: "clock", needs: "midi" });
    return uses;
  }
  const everywhere = (what: Use["what"], needs: Kind, at?: string) =>
    uses.push({ scene: null, what, needs, at });
  const chosen = setup.controls?.scene;
  if (chosen && Array.isArray(chosen.scenes)) {
    if (chosen.from === name) everywhere("choice", "selector");
  } else if (chosen) {
    for (const [scene, by] of Object.entries(chosen)) {
      if (by === name) everywhere("scene", "on_off", scene);
    }
  }
  for (const [group, buttons] of Object.entries(setup.selectors ?? {})) {
    if (name in buttons) everywhere("group", "on_off", group);
  }
  if (typeof clock?.tempo === "object" && clock.tempo.from === name) everywhere("tempo", "unipolar");
  if (clock?.from === name) everywhere("clock", "midi");
  if (clock?.play === name) everywhere("play", "on_off");
  if (doc["hardware.toml"].panic === name) everywhere("panic", "on_off");
  if (doc["hardware.toml"].live === name) everywhere("live", "on_off");
  return uses;
}

/** The names of the positions of a selector where it is used, and how many
 * positions it has there. 0 if nothing tells. */
export function choicesOf(doc: Doc, name: string, config: Config) {
  let [names, size]: [string[], number] = [[], 0];
  const chosen = doc["setup.toml"].controls?.scene;
  if (chosen && Array.isArray(chosen.scenes) && chosen.from === name) names = chosen.scenes;
  for (const { patch = "", at = "" } of usesOf(doc, name, "inputs", config)) {
    const file = doc[pathOf(patch)];
    for (const part of [file?.inputs?.[at], file?.params?.[at]]) {
      if (typeof part !== "object") continue;
      const about: { names?: string[]; options?: unknown[]; positions?: number } = part;
      if (!names.length) names = about.names ?? [];
      size ||= about.options?.length ?? about.positions ?? 0;
    }
  }
  return { names, size: Math.max(size, names.length) };
}

/** The names that `source` gives to its controls. */
export const controlsOf = (hardware: Hardware, source: string) =>
  Object.entries(hardware.inputs ?? {})
    .filter(([, input]) => input.source === source)
    .map(([name]) => name);

/** The links of a control that cannot take what it gives now. */
export const brokenUses = (doc: Doc, name: string, config: Config) => {
  const input = doc["hardware.toml"].inputs?.[name];
  if (!input || isDevice(input)) return [];
  const kind = kindOf(input);
  return usesOf(doc, name, "inputs", config).filter(({ needs }) => !fits(kind, needs));
};

/** Removes some links, or all those of a name. A route that cannot do without
 * one goes with it. */
export function unlink(
  doc: Doc,
  name: string,
  side: Side,
  config: Config,
  goes: (needs: Kind) => boolean = () => true,
) {
  const setup = doc["setup.toml"];
  const without = (names: Names): Names | undefined => {
    const left = list(names).filter((other) => other !== name);
    return left.length ? (typeof names === "string" ? names : left) : undefined;
  };
  /** Returns whether the route stays. */
  const cut = (route: RouteFile): boolean => {
    const patch = route.use ?? "thru";
    const about = aboutPatch(doc, patch, config);
    const plugs = about?.[side] ?? {};
    const alone = side === "inputs" ? "from" : "to";
    const names = route[alone];
    const [only = ""] = Object.keys(plugs);
    if (names !== undefined && list(names).includes(name) && goes(plugs[only]?.type ?? "midi")) {
      const left = without(names);
      if (left === undefined && !plugs[only]?.optional) return false;
      if (left === undefined) delete route[alone];
      else route[alone] = left;
    }
    const all = route[side];
    for (const [at, names] of Object.entries(all ?? {})) {
      if (!all || !list(names).includes(name) || !goes(plugs[at]?.type ?? "midi")) continue;
      const left = without(names);
      if (left === undefined && !plugs[at]?.optional) return false;
      if (left === undefined) delete all[at];
      else all[at] = left;
    }
    if (all && !Object.keys(all).length) delete route[side];
    if (side === "outputs") return true;
    const { params } = route;
    for (const [at, value] of Object.entries(params ?? {})) {
      const needs = about?.params[at];
      if (!params || value !== name || !needs || !goes(needs)) continue;
      const parameter = parameters(doc, patch)?.[at];
      if (parameter && parameter.default === undefined) return false;
      delete params[at];
    }
    if (params && !Object.keys(params).length) delete route.params;
    return true;
  };
  const scenes = Object.values(setup.scenes ?? {});
  for (const place of [setup, ...scenes]) {
    if (place.routes) {
      place.routes = place.routes.filter(cut);
      if (!place.routes.length) delete place.routes;
    }
    if (side === "outputs" && place.send) {
      place.send = place.send.flatMap((block) => {
        const to = without(block.to);
        return to === undefined ? [] : [{ ...block, to }];
      });
      if (!place.send.length) delete place.send;
    }
  }
  const { clock } = setup;
  if (side === "outputs") {
    if (clock?.to !== undefined && list(clock.to).includes(name)) {
      const to = without(clock.to);
      if (to === undefined) delete clock.to;
      else clock.to = to;
    }
    return;
  }
  const chosen = setup.controls?.scene;
  if (setup.controls && chosen && Array.isArray(chosen.scenes)) {
    if (chosen.from === name && goes("selector")) delete setup.controls.scene;
  } else if (setup.controls && chosen && goes("on_off")) {
    const scenes = chosen as Record<string, string>;
    for (const [scene, by] of Object.entries(scenes)) if (by === name) delete scenes[scene];
    if (!Object.keys(scenes).length) delete setup.controls.scene;
  }
  if (setup.controls && !Object.keys(setup.controls).length) delete setup.controls;
  for (const [group, buttons] of Object.entries(setup.selectors ?? {})) {
    if (!(name in buttons) || !goes("on_off")) continue;
    delete buttons[name];
    if (Object.keys(buttons).length) continue;
    // A group without a button chooses nothing.
    delete setup.selectors?.[group];
    unlink(doc, group, "inputs", config);
  }
  if (setup.selectors && !Object.keys(setup.selectors).length) delete setup.selectors;
  if (clock && typeof clock.tempo === "object" && clock.tempo.from === name && goes("unipolar")) {
    clock.tempo = clock.tempo.default ?? "120bpm";
  }
  if (clock?.from === name && goes("midi")) delete clock.from;
  if (clock?.play === name && goes("on_off")) delete clock.play;
  if (doc["hardware.toml"].panic === name && goes("on_off")) delete doc["hardware.toml"].panic;
  if (doc["hardware.toml"].live === name && goes("on_off")) delete doc["hardware.toml"].live;
}

/** Deletes a device or a control, and all that depends on it. */
export function remove(doc: Doc, name: string, side: Side, config: Config) {
  const hardware = doc["hardware.toml"];
  const gone = side === "inputs" ? [...controlsOf(hardware, name), name] : [name];
  for (const each of gone) {
    unlink(doc, each, side, config);
    delete hardware[side]?.[each];
  }
}

export const renamed = <T>(all: Record<string, T>, from: string, to: string): Record<string, T> =>
  Object.fromEntries(Object.entries(all).map(([name, item]) => [name === from ? to : name, item]));

/** Gives another name, everywhere. */
export function rename(doc: Doc, from: string, to: string, side: Side, config: Config) {
  const hardware = doc["hardware.toml"];
  const setup = doc["setup.toml"];
  const other = (names: Names): Names =>
    typeof names === "string"
      ? names === from
        ? to
        : names
      : names.map((name) => (name === from ? to : name));
  const [alone, plugs] = side === "inputs" ? (["from", "inputs"] as const) : (["to", "outputs"] as const);
  for (const route of routesOf(setup).flatMap(({ routes }) => routes)) {
    const names = route[alone];
    if (names !== undefined) route[alone] = other(names);
    const all = route[plugs];
    if (all) for (const at of Object.keys(all)) all[at] = other(all[at] ?? []);
    const { params } = route;
    if (side === "outputs" || !params) continue;
    for (const at of Object.keys(params)) {
      // A word that an option of the patch also has is not a name.
      if (params[at] === from && aboutPatch(doc, route.use ?? "thru", config)?.params[at]) params[at] = to;
    }
  }
  if (hardware[side]) hardware[side] = renamed<Input>(hardware[side], from, to);
  const { clock } = setup;
  if (side === "outputs") {
    for (const place of [setup, ...Object.values(setup.scenes ?? {})]) {
      for (const block of place.send ?? []) block.to = other(block.to);
    }
    if (clock?.to !== undefined) clock.to = other(clock.to);
    return;
  }
  for (const input of Object.values(hardware.inputs ?? {})) {
    if (input.source === from) input.source = to;
  }
  if (hardware.panic === from) hardware.panic = to;
  if (hardware.live === from) hardware.live = to;
  const chosen = setup.controls?.scene;
  if (chosen && Array.isArray(chosen.scenes)) {
    if (chosen.from === from) chosen.from = to;
  } else if (chosen) {
    const scenes = chosen as Record<string, string>;
    for (const scene of Object.keys(scenes)) if (scenes[scene] === from) scenes[scene] = to;
  }
  for (const [group, buttons] of Object.entries(setup.selectors ?? {})) {
    if (setup.selectors && from in buttons) setup.selectors[group] = renamed(buttons, from, to);
  }
  if (!clock) return;
  if (typeof clock.tempo === "object" && clock.tempo.from === from) clock.tempo.from = to;
  if (clock.from === from) clock.from = to;
  if (clock.play === from) clock.play = to;
}

/** What TOML takes without quotes. */
export const cleanName = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^\w-]+/g, "_");

/** A name that nothing has: a group of buttons is used like an input. */
export function isFree(doc: Doc, name: string, side: Side): boolean {
  const taken = (all: object | undefined) => all !== undefined && Object.hasOwn(all, name);
  if (taken(doc["hardware.toml"][side])) return false;
  return side === "outputs" || !taken(doc["setup.toml"].selectors);
}

export function freeName(doc: Doc, base: string, side: Side): string {
  let name = base;
  for (let count = 2; !isFree(doc, name, side); count++) name = `${base}_${count}`;
  return name;
}

/** Adds a control after the others of its device, or a device at the end. */
export function add(doc: Doc, name: string, side: Side, item: Input) {
  const hardware = doc["hardware.toml"];
  const all = Object.entries(hardware[side] ?? {});
  const place = item.source
    ? all.findLastIndex(([other, { source }]: [string, Input]) =>
        [other, source].includes(item.source),
      )
    : -1;
  all.splice(place < 0 ? all.length : place + 1, 0, [name, item]);
  hardware[side] = Object.fromEntries(all);
}

/** Keeps the old reading for the links that it has, and gives the new one
 * another name. */
export function keepBoth(doc: Doc, name: string, was: Input, other: string) {
  const input = doc["hardware.toml"].inputs?.[name];
  if (!input || !doc["hardware.toml"].inputs) return;
  doc["hardware.toml"].inputs[name] = structuredClone(was);
  const all = Object.entries(doc["hardware.toml"].inputs);
  all.splice(all.findIndex(([other]) => other === name) + 1, 0, [other, input]);
  doc["hardware.toml"].inputs = Object.fromEntries(all);
}
