import { expect, test } from "vitest";
import type { Config, Hardware, Port } from "../../src/lib/config";
import type { Doc } from "../../src/lib/doc";
import { designate, isFrom, isOf, nameFor, wayOf } from "../../src/lib/ports";
import {
  HEADER,
  chipPin,
  expander,
  freeSerial,
  groundNear,
  isFreePin,
  place,
  places,
  users,
} from "../../src/lib/wiring";
import demo from "../demo.json";

const hardware = (demo as unknown as Config).files["hardware.toml"];

test("a device is designated by its name, or more precisely", () => {
  const mini: Port = {
    name: "Launchpad Mini:Launchpad Mini MIDI 1",
    device: "Launchpad Mini",
    usb: { id: "1111:0001", serial: null, path: "1-1.4" },
    sends: true,
    receives: true,
  };
  expect(nameFor(mini)).toBe("launchpad");
  const device = { type: "midi", device: mini.device, usb_id: "x" };
  designate(device, "socket", mini.usb);
  expect([wayOf(device), device]).toEqual([
    "socket",
    { type: "midi", device: "Launchpad Mini", usb_path: "1-1.4" },
  ]);
  designate(device, "name", null);
  expect(wayOf(device)).toBe("name");
});

test("what is heard is that of a control", () => {
  const doc: Doc = { "hardware.toml": structuredClone(hardware), "setup.toml": {} };
  const draft = doc["hardware.toml"] as Required<Hardware>;
  // Renamed in the draft, but not yet for the engine.
  draft.inputs.level = draft.inputs.volume ?? { type: "" };
  delete draft.inputs.volume;
  const cc = { type: "cc", channel: 1, cc: 16, value: 3 };
  const from = ["controller"];
  expect(isFrom({ ...cc, from }, "controller", doc, hardware)).toBe(true);
  expect(isFrom({ ...cc, from }, "keyboard", doc, hardware)).toBe(false);
  // The port of no device.
  expect(isFrom({ ...cc, port: "x", from: [] }, "controller", doc, hardware)).toBe(false);
  expect(isFrom({ type: "adc", input: "volume" }, "level", doc, hardware)).toBe(true);
  expect(isFrom({ type: "adc", input: "volume" }, "hold", doc, hardware)).toBe(false);
  const knob = draft.inputs.filter_knob ?? { type: "" };
  expect([isOf(cc, knob), isOf({ ...cc, cc: 17 }, knob)]).toEqual([true, false]);
});

test("the pins of the Pi have one use each", () => {
  const used = users(hardware);
  expect([used.get(17), used.get(9), used.get(14), used.get(2)]).toEqual([
    "hold",
    "MCP3008",
    "synth",
    "I2C",
  ]);
  const free = HEADER.filter((pin) => typeof pin === "number" && isFreePin(pin, used));
  expect(free.sort((a, b) => Number(a) - Number(b))).toEqual([
    4, 5, 6, 12, 13, 16, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
  ]);
  // The physical pins of docs/hardware.
  expect([5, 13, 17, 21].map(place)).toEqual([29, 33, 11, 40]);
  expect([groundNear(29), groundNear(11), groundNear(40)]).toEqual([30, 9, 39]);
  expect(["GPA0", "GPA6", "GPB0", "CH7"].map(chipPin)).toEqual([21, 27, 1, 8]);
  // The only output has the usual port, under both its names.
  expect(freeSerial(hardware, "outputs", ["ttyAMA0", "ttyS0"])).toEqual([]);
  expect(freeSerial(hardware, "outputs", ["ttyAMA0", "ttyAMA3"])).toEqual(["ttyAMA3"]);
  expect(freeSerial(hardware, "inputs", [])).toEqual(["ttyAMA0"]);
  expect(expander(hardware)?.interrupt).toBe("GPIO22");
  expect(places(hardware, "mcp3008")[0]).toEqual({ pin: "CH0", user: "volume" });
  expect(places(hardware, "mcp23017")).toHaveLength(14);
});
