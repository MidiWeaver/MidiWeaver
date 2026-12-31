/** The changes that the page of the setup makes to the routes, and to the
 * groups of buttons.
 *
 * Every change is a function that is given a copy of the files. A link that is
 * removed leaves its route, even if it can no longer play: someone may be about
 * to link something else. */
import {
  type Config,
  type Input,
  type Kind,
  type Names,
  type ParamFile,
  type RouteFile,
  type Setup,
  list,
} from "./config";
import {
  type Doc,
  type Side,
  aboutPatch,
  fits,
  followed,
  freeName,
  isDevice,
  kindOf,
  patchesOf,
  pathOf,
  rename,
  renamed,
  unlink,
} from "./doc";
import { operands } from "./patch";
import { settingOf } from "./settings";

/** A route of a scene, or of all of them if it is `null`. */
export interface Place {
  scene: string | null;
  at: number;
}

export const SYSTEM = ["thru", "set_channel", "to_cc", "to_note"] as const;
/** Those of the patches of the system. */
const PARAMS: Record<string, Record<string, ParamFile>> = {
  set_channel: { channel: { type: "channel" } },
  to_cc: { cc: { type: "cc" }, channel: { type: "channel" } },
  to_note: {
    note: { type: "note" },
    channel: { type: "channel" },
    velocity: { type: "unipolar", default: 0.79 },
  },
};

export const useOf = (route: RouteFile) => route.use ?? "thru";
export const paramsOf = (doc: Doc, use: string): Record<string, ParamFile> =>
  doc[pathOf(use)]?.params ?? PARAMS[use] ?? {};

const holder = (setup: Setup, scene: string | null) =>
  scene === null ? setup : setup.scenes?.[scene];
export const routeAt = (doc: Doc, { scene, at }: Place): RouteFile | undefined =>
  holder(doc["setup.toml"], scene)?.routes?.[at];

/** The type of everything that a route can receive. */
export function kindsOf(doc: Doc): Record<string, Kind> {
  const inputs = Object.entries(doc["hardware.toml"].inputs ?? {});
  const groups = Object.keys(doc["setup.toml"].selectors ?? {});
  return Object.fromEntries([
    ...inputs.map(([name, input]): [string, Kind] => [name, kindOf(input)]),
    ...groups.map((name): [string, Kind] => [name, "selector"]),
  ]);
}

/** An input or an output of a route, and what it is linked to. */
export interface End {
  name: string;
  kind: Kind;
  names: string[];
  optional: boolean;
  /** Its patch combines it with others: it takes a single control. */
  single: boolean;
}

/** The inputs of a patch that take a single control. */
function singles(doc: Doc, use: string): Set<string> {
  const found = new Set<string>();
  for (const { from, through = [] } of doc[pathOf(use)]?.flows ?? []) {
    const read = through.flatMap(operands);
    if (!read.length) continue;
    for (const name of read) found.add(name);
    const isShared = through.some(({ node }) => node === "envelope" || node === "lfo");
    if (from !== undefined && !isShared) found.add(from);
  }
  return found;
}

export function endsOf(doc: Doc, route: RouteFile, side: Side, config: Config): End[] {
  const use = useOf(route);
  const plugs = Object.entries(aboutPatch(doc, use, config)?.[side] ?? {});
  const alone = plugs.length === 1 ? route[side === "inputs" ? "from" : "to"] : undefined;
  const single = side === "inputs" ? singles(doc, use) : new Set();
  return plugs.map(([name, { type, optional }]) => ({
    name,
    kind: type,
    names: list(route[side]?.[name] ?? alone),
    optional,
    single: single.has(name),
  }));
}

/** Links an input or an output to exactly these names. */
export function setEnd(
  doc: Doc,
  route: RouteFile,
  side: Side,
  plug: string,
  names: string[],
  config: Config,
) {
  const value: Names | undefined = names.length > 1 ? names : names[0];
  const alone = side === "inputs" ? "from" : "to";
  const plugs = Object.keys(aboutPatch(doc, useOf(route), config)?.[side] ?? {});
  if (plugs.length === 1 && !route[side]) {
    if (value === undefined) delete route[alone];
    else route[alone] = value;
    return;
  }
  const all = { ...route[side] };
  if (value === undefined) delete all[plug];
  else all[plug] = value;
  if (Object.keys(all).length) route[side] = all;
  else delete route[side];
}

export function setParam(route: RouteFile, name: string, value: unknown) {
  const params = { ...route.params };
  if (value === undefined) delete params[name];
  else params[name] = value;
  if (Object.keys(params).length) route.params = params;
  else delete route.params;
}

/** The control that a parameter follows, if it does. */
export function followedBy(doc: Doc, route: RouteFile, name: string): string | null {
  const param = paramsOf(doc, useOf(route))[name];
  const value = route.params?.[name];
  return param && followed(param) && typeof value === "string" ? value : null;
}

/** Whether the patch itself moves a parameter: nothing else can. */
export const isInner = (doc: Doc, use: string, name: string): boolean =>
  doc[pathOf(use)]?.flows?.some(({ to }) => to === `$${name}`) ?? false;

/** Adds a control to an input, or in place of the one that it had. */
export function plugIn(
  doc: Doc,
  route: RouteFile,
  what: "inputs" | "params",
  plug: string,
  name: string,
  config: Config,
) {
  if (what === "params") return setParam(route, plug, name);
  const end = endsOf(doc, route, "inputs", config).find((end) => end.name === plug);
  if (!end || end.names.includes(name)) return;
  setEnd(doc, route, "inputs", plug, end.single ? [name] : [...end.names, name], config);
}

export function plugOut(
  doc: Doc,
  route: RouteFile,
  plug: string,
  output: string,
  config: Config,
) {
  const end = endsOf(doc, route, "outputs", config).find((end) => end.name === plug);
  if (!end || end.names.includes(output)) return;
  setEnd(doc, route, "outputs", plug, [...end.names, output], config);
}

/** What a route still needs before it can play. */
export function missing(doc: Doc, route: RouteFile, config: Config): string[] {
  const ends = [
    ...endsOf(doc, route, "inputs", config),
    ...endsOf(doc, route, "outputs", config),
  ];
  const params = Object.entries(paramsOf(doc, useOf(route)));
  return [
    ...ends.filter(({ names, optional }) => !names.length && !optional).map(({ name }) => name),
    ...params
      .filter(([name, param]) => param.default === undefined && route.params?.[name] === undefined)
      .map(([name]) => name),
  ];
}

/** Where a control can go in a patch: its first input that fits, or a
 * parameter. */
export function entryOf(doc: Doc, use: string, kind: Kind, config: Config) {
  const about = aboutPatch(doc, use, config);
  const input = Object.entries(about?.inputs ?? {}).find(([, { type }]) => fits(kind, type));
  if (input) return { what: "inputs" as const, name: input[0] };
  // The velocity of a note without anything to play it is of no use.
  if (about?.system) return null;
  const param = Object.entries(about?.params ?? {}).find(
    ([name, type]) => type !== null && fits(kind, type) && !isInner(doc, use, name),
  );
  return param ? { what: "params" as const, name: param[0] } : null;
}

/** The patches that can take a control, those of the system first. */
export const patchesFor = (doc: Doc, kind: Kind | null, config: Config): string[] =>
  [...SYSTEM, ...patchesOf(doc).toSorted((a, b) => a.localeCompare(b))].filter(
    (use) => kind === null || entryOf(doc, use, kind, config) !== null,
  );

const STARTS: Partial<Record<ParamFile["type"], unknown>> = {
  channel: 1,
  note: 36,
  cc: 7,
  semitones: 0,
  intervals: [0],
  bank: 0,
  duration: "100ms",
  on_off: false,
  selector: 0,
};
/** A value for a parameter that must have one. */
export const startOf = (param: ParamFile): unknown =>
  param.default ?? STARTS[param.type] ?? settingOf(param)?.min ?? 0;

/** A route through a patch, linked at both ends as far as possible. */
export function newRoute(
  doc: Doc,
  use: string,
  from: string | null,
  to: string | null,
  config: Config,
): RouteFile {
  const kind = from === null ? undefined : kindsOf(doc)[from];
  const entry = kind ? entryOf(doc, use, kind, config) : null;
  const params: Record<string, unknown> = {};
  for (const [name, param] of Object.entries(paramsOf(doc, use))) {
    if (param.default === undefined) params[name] = startOf(param);
  }
  // A CC goes on with its number, and drums are on channel 10.
  const cc = from === null ? undefined : doc["hardware.toml"].inputs?.[from]?.cc;
  if (use === "to_cc" && cc !== undefined) params.cc = cc;
  if (use === "to_note") params.channel = 10;
  if (entry?.what === "params") params[entry.name] = from;
  const linked: RouteFile = {};
  if (from !== null && entry?.what === "inputs") {
    setEnd(doc, Object.assign(linked, { use }), "inputs", entry.name, [from], config);
  }
  const outputs = Object.keys(aboutPatch(doc, use, config)?.outputs ?? {});
  const [out] = outputs;
  if (to !== null && out !== undefined) {
    setEnd(doc, Object.assign(linked, { use }), "outputs", out, [to], config);
  }
  // In the order in which one reads it.
  return {
    ...(linked.from === undefined ? {} : { from: linked.from }),
    ...(use === "thru" ? {} : { use }),
    ...(linked.inputs ? { inputs: linked.inputs } : {}),
    ...(Object.keys(params).length ? { params } : {}),
    ...(linked.to === undefined ? {} : { to: linked.to }),
    ...(linked.outputs ? { outputs: linked.outputs } : {}),
  };
}

export function addRoute(doc: Doc, scene: string | null, route: RouteFile): Place | null {
  const place = holder(doc["setup.toml"], scene);
  if (!place) return null;
  place.routes = [...(place.routes ?? []), route];
  return { scene, at: place.routes.length - 1 };
}

export function dropRoute(doc: Doc, { scene, at }: Place) {
  const place = holder(doc["setup.toml"], scene);
  if (!place?.routes) return;
  place.routes = place.routes.toSpliced(at, 1);
  if (!place.routes.length) delete place.routes;
}

/** The controls that are on or off: they can be grouped, or start a scene. */
export const buttonsOf = (doc: Doc): string[] =>
  Object.entries(doc["hardware.toml"].inputs ?? {})
    .filter(([, input]) => !isDevice(input) && kindOf(input) === "on_off")
    .map(([name]) => name);
export const controlsGiving = (doc: Doc, kind: Kind): string[] =>
  Object.entries(kindsOf(doc)).flatMap(([name, each]) => (each === kind ? [name] : []));
const isWiredSwitch = (input: Input) => input.type === "switch" && kindOf(input) === "on_off";
/** Those that can do something for the whole setup. */
export const wiredSwitches = (doc: Doc): string[] =>
  Object.entries(doc["hardware.toml"].inputs ?? {}).flatMap(([name, input]) =>
    isWiredSwitch(input) ? [name] : [],
  );

/** Puts a button in a group, at the first position that none selects yet.
 * `size` is how many there are, 0 if nothing tells. */
export function addButton(doc: Doc, group: string, button: string, size: number) {
  const buttons = doc["setup.toml"].selectors?.[group];
  if (!buttons || button in buttons) return;
  const taken = Object.values(buttons);
  let position = 0;
  while (taken.includes(position)) position++;
  buttons[button] = Math.min(position, (size || 128) - 1);
}

export function addGroup(doc: Doc, base: string): string {
  const name = freeName(doc, base, "inputs");
  const setup = doc["setup.toml"];
  setup.selectors = { ...setup.selectors, [name]: {} };
  return name;
}

export function renameGroup(doc: Doc, from: string, to: string, config: Config) {
  rename(doc, from, to, "inputs", config);
  const setup = doc["setup.toml"];
  if (setup.selectors) setup.selectors = renamed(setup.selectors, from, to);
}

/** The routes that cannot do without it go with it. */
export function dropGroup(doc: Doc, name: string, config: Config) {
  unlink(doc, name, "inputs", config);
  const setup = doc["setup.toml"];
  delete setup.selectors?.[name];
  if (setup.selectors && !Object.keys(setup.selectors).length) delete setup.selectors;
}
