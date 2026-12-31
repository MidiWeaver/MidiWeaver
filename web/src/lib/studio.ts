/**
 * What the page draws: the devices on the left, the patches in the middle, the
 * outputs on the right, and what links them.
 *
 * Everything that can be linked has a name of its own, a node:
 * - `s:pedal`, an input or a group of buttons;
 * - `p:2|cutoff`, an input or a parameter of the third route;
 * - `o:2|synth|1|cc|74`, a kind of message that this route sends;
 * - `r:synth|1|cc|74`, the same once it has arrived, whoever sends it;
 * - `l:2|pedal`, a control that this route also lets through as a message.
 *
 * A box is not a node: it stands for all the nodes that it holds.
 */
import {
  type Config,
  type Input,
  type Kind,
  type MessageKind,
  type RouteFile,
  type Send,
  type Value,
  list,
} from "./config";
import { type IconName, isIcon } from "./icons";
import type { Words } from "./words";

export interface Row {
  id: string;
  name: string;
  kind: Kind;
  icon: IconName;
  /** What the control sends, such as `CC 74`. */
  code: string;
  text: string;
  /** Whether it is taken out of the messages of its device, if it has one. */
  exclusive: boolean | null;
}

export interface Device {
  id: string;
  /** `null` for what is wired to the Pi. */
  name: string | null;
  port: string;
  icon: IconName;
  rows: Row[];
}

export interface Group {
  id: string;
  name: string;
  rows: { id: string; name: string; position: string }[];
}

export interface Route {
  id: string;
  name: string;
  /** Where it is in the files. */
  place: { scene: string | null; at: number };
  use: string;
  /** The name in the files, if `name` is another one. */
  file: string;
  /** Its name shows what it makes. */
  makes: boolean;
  /** It is active whatever the scene that is shown. */
  always: boolean;
  code: string;
  text: string;
  /** The parameters that nothing moves. */
  settings: string;
  inputs: Socket[];
  outputs: Socket[];
}

export interface Socket {
  id: string;
  name: string;
  kind: Kind;
  parameter: boolean;
  /** What is linked to it. */
  to: string[];
}

export interface Output {
  id: string;
  name: string;
  port: string;
  icon: IconName;
  channels: { title: string; rows: Message[] }[];
}

export interface Message {
  id: string;
  code: string;
  name: string;
  text: string;
  clash: boolean;
}

export interface Cable {
  /** The plugs at both ends. */
  from: string;
  to: string;
  /** The nodes at both ends. */
  start: string;
  end: string;
  kind: Kind | "note";
}

export interface Studio {
  devices: Device[];
  groups: Group[];
  routes: Route[];
  outputs: Output[];
  cables: Cable[];
  /** From each node to those after it, and before it. */
  next: Map<string, string[]>;
  previous: Map<string, string[]>;
  /** The nodes in each box. */
  boxes: Map<string, string[]>;
  /** For a control that a route lets through, the plugs that it goes by. */
  ways: Map<string, string[]>;
}

const DEVICES = ["midi", "midi_din"];
const PLAIN: Record<Kind, IconName> = {
  midi: "midi",
  unipolar: "knob",
  bipolar: "center_knob",
  on_off: "button",
  selector: "selector",
};
const ORDER: MessageKind[] = [
  "clock",
  "note",
  "cc",
  "pitchbend",
  "aftertouch",
  "program",
  "sysex",
  "other",
];

const push = <T>(map: Map<string, T[]>, key: string, item: T) => {
  const items = map.get(key);
  if (items) items.push(item);
  else map.set(key, [item]);
};

/** The place and the file of each route, in the same order as `config.routes`. */
function routeFiles(config: Config): { at: number; file: RouteFile }[] {
  const setup = config.files["setup.toml"];
  const seen = new Map<string | null, number>();
  return config.routes.map(({ scene }) => {
    const all = scene === null ? setup.routes : setup.scenes?.[scene]?.routes;
    const place = seen.get(scene) ?? 0;
    seen.set(scene, place + 1);
    return { at: place, file: all?.[place] ?? {} };
  });
}

interface Declared {
  names?: string[];
  options?: unknown[];
}

const declared = (config: Config, patch: string, part: "inputs" | "params", name: string) => {
  const found = config.files[`patches/${patch}.toml`]?.[part]?.[name];
  return typeof found === "object" && found !== null ? (found as Declared) : {};
};

/** What a route connects: the names of the inputs of its patch, then of its
 * parameters that something moves. */
function sockets(config: Config, file: RouteFile) {
  const use = file.use ?? "thru";
  const patch = config.patches[use];
  if (!patch) return [];
  const own = config.files[`patches/${use}.toml`];
  // In the order of the file, if there is one.
  const names = Object.keys(own?.inputs ?? patch.inputs);
  const only = names.length === 1 ? file.from : undefined;
  const inputs = names.map((name) => ({
    name,
    kind: patch.inputs[name]?.type ?? "midi",
    parameter: false,
    from: list(file.inputs?.[name] ?? only),
  }));
  const params = Object.entries(file.params ?? {}).flatMap(([name, value]) => {
    const kind = patch.params[name];
    const moved = kind && typeof value === "string" && value in config.inputs;
    return moved ? [{ name, kind, parameter: true, from: [value] }] : [];
  });
  return [...inputs, ...params];
}

/** The names that the positions of a control have where it is used. */
export function positionNames(config: Config, control: string): string[] {
  const setup = config.files["setup.toml"];
  const scene = setup.controls?.scene;
  if (scene && Array.isArray(scene.scenes) && scene.from === control) return scene.scenes;
  for (const { file } of routeFiles(config)) {
    for (const socket of sockets(config, file)) {
      if (!socket.from.includes(control)) continue;
      const part = socket.parameter ? "params" : "inputs";
      const names = declared(config, file.use ?? "thru", part, socket.name).names;
      if (names) return names;
    }
  }
  return [];
}

const position = (names: string[], place: number) =>
  names[place] === undefined ? `${place}` : `${names[place]} (${place})`;

export function valueText(kind: Kind, value: Value, names: string[], w: Words): string {
  if (typeof value === "boolean") return value ? w.on : w.off;
  return kind === "selector" ? position(names, value) : w.percent(Math.round(value * 100));
}

/** What a control does outside the routes. */
function role(config: Config, name: string, w: Words): string {
  const setup = config.files["setup.toml"];
  const scene = setup.controls?.scene;
  if (scene) {
    if (Array.isArray(scene.scenes)) {
      if (scene.from === name) return w.picksScene;
    } else {
      const started = Object.entries(scene).find(([, input]) => input === name);
      if (started) return w.starts(started[0]);
    }
  }
  for (const [group, buttons] of Object.entries(setup.selectors ?? {})) {
    const place = buttons[name];
    if (place !== undefined) return w.picks(position(positionNames(config, group), place));
  }
  const { clock } = setup;
  if (clock?.play === name) return w.playsClock;
  if (typeof clock?.tempo === "object" && clock.tempo.from === name) return w.setsTempo;
  if (clock?.from === name) return w.givesTempo;
  const { panic, live } = config.files["hardware.toml"];
  return panic === name ? w.panics : live === name ? w.locks : "";
}

export function sentBy(input: Input, w: Words): string {
  switch (input.type) {
    case "cc":
      return `CC ${input.cc}`;
    case "note":
      return `note ${input.note}`;
    case "adc":
      return `${(input.chip ?? "").toUpperCase()} ${input.channel}`;
    case "switch":
      return input.pin ?? "";
    case "encoder":
      return (input.pins ?? []).join(" ");
    case "pitchbend":
    case "aftertouch":
    case "program":
      return w.messages[input.type];
    default:
      return "";
  }
}

export const icon = (input: { icon?: string }, plain: IconName): IconName =>
  isIcon(input.icon) ? input.icon : plain;

/** What a scene shows, or, without one, what is active in all of them. */
export function studio(config: Config, view: string | null, w: Words): Studio {
  const hardware = config.files["hardware.toml"];
  const setup = config.files["setup.toml"];
  const inputs = hardware.inputs ?? {};
  const outputs = hardware.outputs ?? {};
  const files = routeFiles(config);
  const next = new Map<string, string[]>();
  const previous = new Map<string, string[]>();
  const boxes = new Map<string, string[]>();
  const ways = new Map<string, string[]>();
  const cables: Cable[] = [];
  const link = (from: string, to: string) => {
    push(next, from, to);
    push(previous, to, from);
  };

  for (const [group, buttons] of Object.entries(setup.selectors ?? {})) {
    for (const button of Object.keys(buttons)) link(`s:${button}`, `s:${group}`);
  }

  // What arrives at each output, with what sends it.
  interface Arrival {
    output: string;
    channel: number | null | undefined;
    kind: MessageKind;
    number: number | null;
    from: Set<string>;
    routes: Set<number>;
  }
  const arrivals = new Map<string, Arrival>();
  const arrive = (
    output: string,
    channel: number | null | undefined,
    kind: MessageKind,
    number: number | null,
    from: string,
    route?: number,
  ) => {
    const key = `${output}|${channel ?? "-"}|${kind}|${number ?? "-"}`;
    let arrival = arrivals.get(key);
    if (!arrival) {
      arrival = { output, channel, kind, number, from: new Set(), routes: new Set() };
      arrivals.set(key, arrival);
    }
    arrival.from.add(from);
    if (route !== undefined) arrival.routes.add(route);
    return key;
  };

  const { clock } = setup;
  for (const output of list(clock?.to)) {
    const { tempo, from, play } = clock ?? {};
    const by = from ?? (typeof tempo === "object" ? tempo.from : undefined);
    const text = by ?? `${tempo}`.replace(/bpm$/, " bpm");
    const key = arrive(output, undefined, "clock", null, text);
    for (const control of [by, play]) if (control) link(`s:${control}`, `r:${key}`);
  }

  const shown = config.routes
    .map((route, place) => ({ ...route, place, at: files[place]?.at ?? 0, file: files[place]?.file ?? {} }))
    .filter(({ scene }) => scene === null || scene === view)
    // Those of the scene first: they are what one comes to see.
    .sort((a, b) => Number(a.scene === null) - Number(b.scene === null) || a.place - b.place);

  const routes = shown.map(({ scene, sends, place, at, file }): Route => {
    const use = file.use ?? "thru";
    const patch = config.patches[use];
    const id = `m:${place}`;
    const [plain, does] = (patch?.system && w.systemPatches[use]) || [use, patch?.about ?? ""];
    const connected = sockets(config, file);
    for (const socket of connected) {
      const node = `p:${place}|${socket.name}`;
      push(boxes, id, node);
      for (const control of socket.from) {
        link(`s:${control}`, node);
        const kind = config.inputs[control] ?? "midi";
        cables.push({ from: `s:${control}`, to: node, start: `s:${control}`, end: node, kind });
      }
    }

    const own = config.files[`patches/${use}.toml`];
    const ports = Object.keys(own?.outputs ?? patch?.outputs ?? {});
    const only = ports.length === 1 ? file.to : undefined;
    const leaves = ports.map((name) => ({ name, to: list(file.outputs?.[name] ?? only) }));
    const send = (
      port: string,
      arrival: string,
      kind: MessageKind,
      reads: string[],
    ) => {
      const node = `o:${place}|${arrival}`;
      for (const read of reads) link(read, node);
      if (cables.some((cable) => cable.start === node)) return;
      link(node, `r:${arrival}`);
      push(boxes, id, node);
      cables.push({
        from: `q:${place}|${port}`,
        to: `r:${arrival}`,
        start: node,
        end: `r:${arrival}`,
        kind: kind === "note" ? "note" : "midi",
      });
    };
    for (const { name, to } of leaves) {
      for (const output of to) {
        for (const sent of sends.filter(({ port }) => port === name)) {
          const reads = connected.filter((socket) => sent.reads.includes(socket.name));
          const key = arrive(output, sent.channel, sent.type, sent.number, use, place);
          send(name, key, sent.type, reads.map((socket) => `p:${place}|${socket.name}`));
          if (sent.type !== "other") continue;
          // The controls of a device that are also messages, among the others.
          const devices = reads.flatMap((socket) => socket.from);
          const way = reads.flatMap(({ name, from }) => [
            `p:${place}|${name}`,
            ...from.map((device) => `s:${device}`),
          ]);
          for (const [control, input] of Object.entries(inputs)) {
            if (!input.source || !devices.includes(input.source) || input.exclusive) continue;
            const kinds: MessageKind[] = ["cc", "pitchbend", "aftertouch", "program"];
            const kind = kinds.find((kind) => kind === input.type);
            if (!kind) continue;
            const channel = sent.channel ?? input.channel;
            const key = arrive(output, channel, kind, input.cc ?? null, w.asIs(control), place);
            const passes = `l:${place}|${control}`;
            link(`s:${control}`, passes);
            ways.set(passes, way);
            send(name, key, kind, [passes]);
          }
        }
      }
    }

    const moved = connected.filter((socket) => socket.parameter).map((socket) => socket.name);
    const fixed = Object.entries(file.params ?? {}).filter(([name]) => !moved.includes(name));
    const setting = ([name, value]: [string, unknown]) => {
      const names = declared(config, use, "params", name).names ?? [];
      const text = typeof value === "number" && names[value] ? names[value] : value;
      return `${name} ${typeof text === "string" ? text : JSON.stringify(text)}`;
    };
    const values = file.params ?? {};
    const channel = typeof values.channel === "number" ? values.channel : null;
    const made = use === "to_cc" ? `CC ${values.cc}` : use === "to_note" ? `note ${values.note}` : "";
    const code = patch?.system && !moved.includes(made.slice(0, 4).trim().toLowerCase()) ? made : "";
    let text = does;
    if (code && channel !== null) text = w.channel(channel);
    if (use === "set_channel" && channel !== null) text = w.toChannel(channel);
    return {
      id,
      name: plain,
      place: { scene, at },
      use,
      file: plain === use ? "" : use,
      makes: use.startsWith("to_"),
      always: scene === null && view !== null,
      code,
      text,
      settings: patch?.system ? "" : fixed.map(setting).join(", "),
      inputs: connected.map(({ name, kind, parameter, from }) => ({
        id: `p:${place}|${name}`,
        name,
        kind,
        parameter,
        to: from,
      })),
      outputs: leaves.map(({ name, to }) => ({
        id: `q:${place}|${name}`,
        name,
        kind: "midi",
        parameter: false,
        to,
      })),
    };
  });

  const used = (name: string) => cables.filter((cable) => cable.from === `s:${name}`).length;
  const row = (name: string): Row => {
    const input = inputs[name] ?? { type: "" };
    const kind = config.inputs[name] ?? "unipolar";
    const does = role(config, name, w);
    const wired = input.source === undefined;
    // In a finished box, where it is wired is nobody's business.
    const code = does || (wired && hardware.locked) ? "" : sentBy(input, w);
    return {
      id: `s:${name}`,
      name,
      kind,
      icon: icon(input, input.type === "encoder" ? "encoder" : PLAIN[kind]),
      code,
      text: does || (!wired && input.channel !== undefined ? w.channel(input.channel) : ""),
      exclusive: wired ? null : (input.exclusive ?? false),
    };
  };
  const names = Object.keys(inputs);
  const devices = names
    .filter((name) => DEVICES.includes(inputs[name]?.type ?? ""))
    .map((name): Device => {
      const input = inputs[name] ?? { type: "" };
      const controls = names.filter((control) => inputs[control]?.source === name);
      const kept = controls.filter((control) => inputs[control]?.exclusive);
      const routes = used(name);
      const does = role(config, name, w);
      let text = routes > 1 ? w.toRoutes(routes) : does;
      if (!routes && !does) text = w.nowhere;
      else if (kept.length > 1) text = w.exceptMany(kept.length);
      else if (kept[0]) text = w.except(kept[0]);
      const all: Row = {
        id: `s:${name}`,
        name: w.allMessages,
        kind: "midi",
        icon: "midi",
        code: "",
        text,
        exclusive: null,
      };
      return {
        id: `d:${name}`,
        name,
        port: input.type === "midi_din" ? "DIN" : (input.device ?? "USB"),
        icon: icon(input, "midi"),
        rows: [all, ...controls.map(row)],
      };
    });
  const wired = names.filter((name) => {
    const input = inputs[name];
    return input && !input.source && !DEVICES.includes(input.type);
  });
  if (wired.length) {
    const port = hardware.locked ? w.locked : w.wired;
    devices.push({ id: "d:", name: null, port, icon: "pi", rows: wired.map(row) });
  }
  for (const device of devices) boxes.set(device.id, device.rows.map(({ id }) => id));

  const groups = Object.entries(setup.selectors ?? {}).map(([name, buttons]): Group => {
    const called = positionNames(config, name);
    return {
      id: `s:${name}`,
      name,
      rows: Object.entries(buttons).map(([button, place]) => ({
        id: `s:${button}`,
        name: button,
        position: position(called, place),
      })),
    };
  });

  const title = (channel: number | null | undefined) =>
    channel === undefined ? w.anyChannel : channel === null ? w.sameChannel : w.channelTitle(channel);
  const place = ({ channel }: Arrival) => (channel === undefined ? 0 : (channel ?? 17));
  const received = Object.entries(outputs).map(([name, output]): Output => {
    const mine = [...arrivals].filter(([, arrival]) => arrival.output === name);
    mine.sort(
      ([, a], [, b]) =>
        place(a) - place(b) ||
        ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind) ||
        (a.number ?? -1) - (b.number ?? -1),
    );
    const channels = new Map<string, Message[]>();
    for (const [key, arrival] of mine) {
      const { kind, number, routes, from } = arrival;
      const code = number === null ? "" : kind === "cc" ? `CC ${number}` : `note ${number}`;
      push(channels, title(arrival.channel), {
        id: `r:${key}`,
        code,
        name: code ? "" : w.messages[kind],
        text: w.and([...from]),
        clash: kind === "cc" && number !== null && routes.size > 1,
      });
      push(boxes, `x:${name}`, `r:${key}`);
    }
    return {
      id: `x:${name}`,
      name,
      port: output.type === "midi_din" ? "DIN" : (output.device ?? "USB"),
      icon: icon(output, output.type === "midi_din" ? "midi" : "usb"),
      channels: [...channels].map(([title, rows]) => ({ title, rows })),
    };
  });

  return { devices, groups, routes, outputs: received, cables, next, previous, boxes, ways };
}

/** Everything that a box or a node is linked to, in both directions. */
export function chain(studio: Studio, chosen: string): Set<string> {
  const start = studio.boxes.get(chosen) ?? [chosen];
  const all = new Set([chosen, ...start]);
  for (const links of [studio.next, studio.previous]) {
    const seen = new Set(start);
    const todo = [...start];
    for (let node = todo.pop(); node !== undefined; node = todo.pop()) {
      for (const other of links.get(node) ?? []) {
        if (seen.has(other)) continue;
        seen.add(other);
        all.add(other);
        todo.push(other);
      }
    }
  }
  for (const node of [...all]) for (const other of studio.ways.get(node) ?? []) all.add(other);
  return all;
}

/** What starts a scene, and what it sends. */
export function sceneText(config: Config, scene: string | null, w: Words): string[] {
  const setup = config.files["setup.toml"];
  const sends = (blocks: Send[] | undefined) =>
    (blocks ?? []).map((block) => {
      const { bank, program, cc } = block;
      const value = (value: number | boolean) =>
        typeof value === "boolean" ? (value ? w.on : w.off) : w.percent(Math.round(value * 100));
      const what = [
        ...(bank === undefined ? [] : [`${w.bank} ${typeof bank === "number" ? bank : bank.join("/")}`]),
        ...(program === undefined ? [] : [`${w.program} ${program}`]),
        ...Object.entries(cc ?? {}).map(([number, level]) => `CC ${number} = ${value(level)}`),
      ];
      return w.sends(w.and(list(block.to)), what.join(", "));
    });
  if (scene === null) return [w.everySays, ...sends(setup.send)];
  const by = setup.controls?.scene;
  let starts = "";
  if (by && Array.isArray(by.scenes)) {
    const places = by.scenes.flatMap((name, place) => (name === scene ? [`${place}`] : []));
    if (places.length && by.from) starts = w.startedAt(w.and(places), String(by.from), places.length > 1);
  } else if (by) {
    const button = (by as Record<string, string>)[scene];
    if (button) starts = w.startedBy(button);
  }
  starts ||= setup.start === scene ? w.firstScene : w.neverStarted;
  return [starts, ...sends(setup.scenes?.[scene]?.send)];
}
