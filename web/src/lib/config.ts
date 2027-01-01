/** What `midiweaver web` sends. */

export type Kind = "midi" | "unipolar" | "bipolar" | "on_off" | "selector";

export interface Problem {
  file: string;
  line: number | null;
  reason: string;
}

/** What a page receives of a valid configuration. */
export interface Config {
  files: Files;
  /** The type of each input and group of buttons. */
  inputs: Record<string, Kind>;
  patches: Record<string, Patch>;
  /** In the order of `setup.toml`, those of every scene first. */
  routes: { scene: string | null; sends: Sent[] }[];
  warnings: Problem[];
}

export interface Patch {
  system: boolean;
  about: string | null;
  inputs: Record<string, Plug>;
  outputs: Record<string, Plug>;
  /** The type of the control that each one can follow. */
  params: Record<string, Kind | null>;
}

export interface Plug {
  type: Kind;
  optional: boolean;
  positions: number | null;
}

export type MessageKind =
  | "note"
  | "cc"
  | "pitchbend"
  | "program"
  | "aftertouch"
  | "clock"
  | "sysex"
  | "other";

export interface Sent {
  port: string;
  channel: number | null;
  type: MessageKind;
  number: number | null;
  reads: string[];
}

/** The files, as they are. They are valid, so only what is read is described. */
export interface Files {
  "hardware.toml": Hardware;
  "setup.toml": Setup;
  [patch: PatchPath]: PatchFile;
}

export type PatchPath = `patches/${string}.toml`;

export interface Hardware {
  inputs?: Record<string, Input>;
  outputs?: Record<string, Output>;
  panic?: string;
  /** The switch that locks the page. */
  live?: string;
  locked?: boolean;
}

export interface Output {
  type: string;
  device?: string;
  usb_id?: string;
  usb_serial?: string;
  usb_path?: string;
  /** Of a DIN socket. */
  port?: string;
  icon?: string;
}

export type Reads = "unipolar" | "bipolar" | "on_off" | "selector";

export interface Input extends Output {
  source?: string;
  channel?: number;
  cc?: number;
  note?: number;
  as?: Reads;
  through?: NodeFile[];
  pickup?: boolean;
  toggle?: boolean;
  exclusive?: boolean;
  release?: "keep" | "zero";
  right?: number;
  left?: number;
  steps?: number;
  clicks_per_pulse?: number;
  chip?: string;
  bus?: string;
  address?: number;
  interrupt?: string;
  pin?: string;
  pins?: string[];
  deadband?: number;
  debounce_ms?: number;
}

/** A node that changes what a control gives. */
export interface NodeFile {
  node: string;
  in?: (number | boolean)[];
  out?: (number | boolean)[];
  at?: number[];
  as?: "unipolar" | "bipolar";
  margin?: number;
  threshold?: number;
  count?: number;
  positions?: number;
  mode?: "value" | "next";
  with?: number | number[];
}

export type Names = string | string[];

export interface RouteFile {
  use?: string;
  from?: Names;
  to?: Names;
  inputs?: Record<string, Names>;
  outputs?: Record<string, Names>;
  params?: Record<string, unknown>;
}

export interface Send {
  to: Names;
  channel: number;
  bank?: number | [number, number];
  program?: number;
  cc?: Record<string, number | boolean>;
}

export interface Setup {
  start?: string;
  resume?: boolean;
  routes?: RouteFile[];
  send?: Send[];
  scenes?: Record<string, { routes?: RouteFile[]; send?: Send[] }>;
  selectors?: Record<string, Record<string, number>>;
  controls?: { scene?: Record<string, string> | { from: string; scenes: string[] } };
  clock?: {
    tempo: string | Tempo;
    from?: string;
    to?: Names;
    play?: string;
  };
}

/** One that a control sets. */
export interface Tempo {
  from: string;
  /** At both ends of its travel. */
  out?: [string, string];
  /** Until it moves. */
  default?: string;
}

export interface PatchFile {
  inputs?: Record<string, PlugFile>;
  outputs?: Record<string, PlugFile>;
  params?: Record<string, ParamFile>;
  signals?: Record<string, PlugFile>;
  flows?: FlowFile[];
}

export type PlugFile = Kind | PlugTable;

export interface PlugTable {
  type: Kind;
  positions?: number;
  names?: string[];
  optional?: boolean;
}

export type ParamKind =
  | "unipolar"
  | "bipolar"
  | "on_off"
  | "selector"
  | "channel"
  | "note"
  | "cc"
  | "semitones"
  | "intervals"
  | "bank"
  | "duration";

export interface ParamFile {
  type: ParamKind;
  default?: unknown;
  /** Of a `selector`. */
  options?: unknown[];
  names?: string[];
}

export interface FlowFile {
  name?: string;
  from?: string;
  through?: PatchNode[];
  to: string;
}

/** A node of a patch: its settings, some of which can be a parameter (`$name`). */
export interface PatchNode {
  node: string;
  [setting: string]: unknown;
}

export interface Engine {
  runs: boolean;
  /** Why it plays nothing. */
  problem: string | null;
  scenes?: string[];
  /** The port of each device, such as `input keyboard`. */
  devices?: Record<string, string | null>;
}

export type Value = number | boolean;

/** Whether nothing can be changed, and the switch that decides it, if it does. */
export interface Stage {
  on: boolean;
  switch: string | null;
}

export interface Live {
  scene: string | null;
  /** `null` without a clock. */
  tempo?: number | null;
  /** Of the controls that have moved. */
  values: Record<string, Value>;
  /** How many messages each device has sent. */
  messages: Record<string, number>;
}

/** In percent of the whole processor. */
export interface Cpu {
  engine: number | null;
  web: number;
  system: number;
  cores: number;
}

export interface Traffic {
  /** Messages per second. */
  rate: number | null;
  /** For a DIN socket: how much of the time the cable is busy, from 0 to 1. */
  cable: number | null;
  /** For a DIN socket: how late the next message would be, in seconds. */
  late: number | null;
}

export interface Load {
  cpu: Cpu | null;
  outputs: Record<string, Traffic> | null;
}

/** What a trial shows, or why there is none. */
export interface Trial {
  /** Of the request that began it. */
  id?: number;
  /** For each flow: what comes in, then what comes out of each node. */
  flows?: (Shown | null)[][];
  outputs?: Record<string, Messages>;
  errors?: string[];
}

export interface Shown {
  unipolar?: number;
  bipolar?: number;
  on_off?: boolean;
  selector?: number;
  /** In seconds. */
  duration?: number;
  midi?: Messages;
}

export interface Messages {
  notes: number[];
  /** The last one first. */
  last: { type: MessageKind; channel: number; number: number | null; value: number }[];
}

export const list = (names: Names | undefined): string[] =>
  names === undefined ? [] : typeof names === "string" ? [names] : names;

/** What is plugged in, and which devices of the draft it is. The server finds them
 * with the rule of the engine. */
export interface Ports {
  /** The devices by name. */
  inputs: Record<string, Found>;
  outputs: Record<string, Found>;
  /** Those that nothing in the draft designates. */
  fresh: Port[];
  /** Where a DIN socket can be wired. */
  serial: string[];
  /** Why there is no MIDI. */
  problem: string | null;
}

/** `null` when nothing can tell. */
export type State = "here" | "away" | "several" | null;

export interface Found {
  state: State;
  ports: Port[];
}

export interface Port {
  name: string;
  /** The part of the name that is enough to designate it. */
  device: string;
  usb: { id: string; serial: string | null; path: string } | null;
  sends: boolean;
  receives: boolean;
}

/** Something that comes from a device, or from what is wired to the Pi. */
export interface Heard {
  /** That of a control in `hardware.toml`, or `pin` for a contact that nothing
   * uses yet. */
  type?: string;
  channel?: number;
  cc?: number;
  note?: number;
  value?: number | boolean;
  /** Its MIDI port, and the inputs of the draft that it is. */
  port?: string;
  from?: string[];
  /** What it can become. Nothing for a release or a command. */
  control?: { type: string; channel: number; cc?: number; note?: number };
  /** What one click the other way can send, if this is one click of an encoder. */
  opposite?: number[];
  /** For what only the engine can read, its name there. */
  input?: string;
  pin?: number;
  /** Why the pins cannot be read. */
  problem?: string;
}

/** What the server says of a draft. */
export interface Checked {
  /** The files that someone else has changed. */
  outdated: string[];
  config: Config | { errors: Problem[] };
  /** The new text of the files. */
  texts: Record<string, string | null>;
}
