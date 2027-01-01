/** The pages of the documentation that explain what is on the screen. */
import type { Input, Output } from "./config";
import { type Side, isDevice, isWired, turns } from "./doc";
import { CALCULATIONS } from "./nodes";
import { NODES } from "./patch";

const SITE = "https://midiweaver.github.io/MidiWeaver/";
const HARDWARE = "reference/hardware-toml";
const SETUP = "reference/setup-toml";
const PATCH = "reference/patch-toml";

/** A page of `docs/`, without its `.md`, and maybe one of its titles. */
export const HELP = {
  enter: "guides/web#2-open-it",
  setup: "guides/web#setup-what-is-connected-to-what",
  patches: "guides/web#patches-transform-what-is-played",
  devices: "guides/web#devices-add-a-knob-a-pedal-a-synthesizer",
  settings: "guides/web#settings-tempo-startup-panic",
  scene: "guides/scenes",
  buttons: `${SETUP}#buttons-that-choose-selectors`,
  system: "reference/system-patches",
  tempo: "guides/tempo",
  boot: "guides/scenes#start-again-after-a-power-cut",
  panic: `${HARDWARE}#panic`,
  live: "guides/web#live-on-stage",
  hardware: HARDWARE,
  setupFile: SETUP,
  patchFile: PATCH,
  plug: `${PATCH}#inputs-and-outputs-inputs-outputs`,
  param: `${PATCH}#parameters-params`,
  line: `${PATCH}#flows-flows`,
  nodes: "nodes/README",
  wiring: "hardware/README",
  usb: "hardware/usb-midi",
  lock: "guides/web#lock-a-finished-box",
  endless: "guides/encoders",
} as const;

/** What is wired, by what the page calls it. */
export const WIRING = {
  switch: "hardware/gpio-switches",
  chip: "hardware/mcp23017",
  encoder: "hardware/encoders",
  adc: "hardware/mcp3008",
  din_in: "hardware/midi-din-in",
  din_out: "hardware/midi-din-out",
} as const;

/** What a controller sends. */
export const MESSAGES: Record<string, string> = {
  cc: `${HARDWARE}#type--cc`,
  note: `${HARDWARE}#type--note`,
  pitchbend: `${HARDWARE}#type--pitchbend-aftertouch-or-program`,
  aftertouch: `${HARDWARE}#type--pitchbend-aftertouch-or-program`,
  program: `${HARDWARE}#type--pitchbend-aftertouch-or-program`,
};

/** A calculation has the page of what it does. */
export function helpOfNode(name: string): string {
  const known: readonly string[] = [...NODES, ...CALCULATIONS];
  return name !== "calc" && known.includes(name) ? `nodes/${name}` : HELP.nodes;
}

export function helpOfControl(input: Input): string {
  if (!isWired(input)) return turns(input) ? HELP.endless : (MESSAGES[input.type] ?? HELP.hardware);
  if (input.type === "switch" && input.chip !== undefined) return WIRING.chip;
  return WIRING[input.type as keyof typeof WIRING] ?? HELP.wiring;
}

export function helpOfDevice(device: Output, side: Side): string {
  if (!isDevice(device) || device.type === "midi") return HELP.usb;
  return side === "inputs" ? WIRING.din_in : WIRING.din_out;
}

export function helpOfFile(file: string): string {
  if (file === "hardware.toml") return HELP.hardware;
  return file === "setup.toml" ? HELP.setupFile : HELP.patchFile;
}

/** Where the site shows it. */
export function address(help: string): string {
  const [page = "", title] = help.split("#");
  return `${SITE}${page.replace(/README$/, "index")}.html${title ? `#${title}` : ""}`;
}
