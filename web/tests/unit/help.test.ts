import { existsSync, readFileSync } from "node:fs";
import { expect, test } from "vitest";
import { HELP, MESSAGES, WIRING, address, helpOfControl, helpOfDevice, helpOfFile, helpOfNode } from "../../src/lib/help";
import { CALCULATIONS } from "../../src/lib/nodes";
import { NODES } from "../../src/lib/patch";

/** The name that the site gives to a title. */
const slug = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^\p{L}\p{N}_\s-]/gu, "")
    .replace(/\s/g, "-");

const nodes = [...NODES, ...CALCULATIONS].map(helpOfNode);
const all = new Set([...Object.values(HELP), ...Object.values(WIRING), ...Object.values(MESSAGES), ...nodes]);

test.each([...all])("the page %s exists", (help) => {
  const [page, title] = help.split("#");
  const file = new URL(`../../../docs/${page}.md`, import.meta.url);
  expect(existsSync(file), `docs/${page}.md`).toBe(true);
  if (title === undefined) return;
  const titles = [...readFileSync(file, "utf8").matchAll(/^#+ (.*)$/gm)].map(([, text]) => slug(text ?? ""));
  expect(titles).toContain(title);
});

test("each thing has its page", () => {
  expect(nodes.filter((help) => help === HELP.nodes)).toHaveLength(1);
  expect(helpOfNode("calc")).toBe(HELP.nodes);
  expect(helpOfNode("sum")).toBe("nodes/sum");
  expect(helpOfNode("not_one")).toBe(HELP.nodes);
  expect(helpOfControl({ type: "cc", source: "controller" })).toBe(MESSAGES.cc);
  expect(helpOfControl({ type: "cc", source: "controller", right: 1, left: 127 })).toBe(HELP.endless);
  expect(helpOfControl({ type: "switch", pin: "GPIO5" })).toBe(WIRING.switch);
  expect(helpOfControl({ type: "switch", chip: "mcp23017", pin: "GPA0" })).toBe(WIRING.chip);
  expect(helpOfControl({ type: "encoder", pins: ["GPIO5", "GPIO6"] })).toBe(WIRING.encoder);
  expect(helpOfControl({ type: "adc" })).toBe(WIRING.adc);
  const keys = { type: "midi", device: "KeyStep" };
  const usb = { id: "1c75:0288", serial: null, path: "1-1.3" };
  const port = { name: "KeyStep:KeyStep MIDI 1", device: "KeyStep", usb, sends: true, receives: true };
  expect(helpOfDevice(keys, "inputs", port)).toBe(HELP.usb);
  expect(helpOfDevice({ ...keys, usb_id: usb.id }, "inputs")).toBe(HELP.usb);
  // Nothing says yet how it is connected.
  expect(helpOfDevice(keys, "inputs")).toBe(HELP.midi);
  const seaboard = { ...port, name: "Seaboard:Seaboard Bluetooth", usb: null };
  expect(helpOfDevice({ type: "midi", device: "Seaboard" }, "inputs", seaboard)).toBe(HELP.bluetooth);
  expect(helpOfDevice({ type: "midi", device: "FluidSynth" }, "outputs")).toBe(HELP.fluidsynth);
  expect(helpOfDevice({ type: "midi", device: "FLUID Synth (812)" }, "outputs")).toBe(HELP.fluidsynth);
  expect(helpOfDevice({ type: "midi_din" }, "outputs")).toBe(WIRING.din_out);
  expect(helpOfFile("patches/bass.toml")).toBe(HELP.patchFile);
});

test("the address is that of the site", () => {
  const site = "https://midiweaver.github.io/MidiWeaver";
  expect(address("nodes/smooth")).toBe(`${site}/nodes/smooth.html`);
  expect(address("nodes/README")).toBe(`${site}/nodes/index.html`);
  expect(address(HELP.panic)).toBe(`${site}/reference/hardware-toml.html#panic`);
});
