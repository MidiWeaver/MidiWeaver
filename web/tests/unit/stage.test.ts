import { expect, test } from "vitest";
import type { Config, Engine } from "../../src/lib/config";
import { breakable, lateOnes, scenesOf, starter, tempoOf, unplugged } from "../../src/lib/stage";
import { load } from "../../src/lib/words";
import demo from "../demo.json" with { type: "json" };

const open = () => structuredClone(demo) as unknown as Config;
const engine = (change: Partial<Engine>): Engine => ({ runs: true, problem: null, ...change });

const w = await load("en");

test("the scenes are those that the engine can start", () => {
  expect(scenesOf(engine({ scenes: ["a"] }), open())).toEqual(["a"]);
  expect(scenesOf(engine({ runs: false }), open())).toEqual(["verse", "chorus"]);
  expect(scenesOf(null, null)).toEqual([]);
});

test("a scene says what starts it", () => {
  const config = open();
  expect(starter(config, "verse")).toBe("button_1");
  expect(starter(config, "other")).toBe("");
  expect(starter(null, "verse")).toBe("");
  const setup = config.files["setup.toml"];
  setup.controls = { scene: { from: "knob", scenes: ["verse", "chorus", "verse"] } };
  expect(starter(config, "verse")).toBe("knob 0, 2");
});

test("the tempo is the one that is heard", () => {
  const config = open();
  const live = { scene: null, values: {}, messages: {} };
  const setup = config.files["setup.toml"];
  expect(tempoOf(config, { ...live, tempo: null })).toBeNull();
  expect(tempoOf(config, null)).toBeNull();
  setup.clock = { tempo: "92.5bpm" };
  expect(tempoOf(config, { ...live, tempo: 92.5 })).toBe(92.5);
  // A device is never that regular.
  setup.clock = { tempo: "92.5bpm", from: "keyboard" };
  expect(tempoOf(config, { ...live, tempo: 125.3 })).toBe(125);
});

test("a device that is unplugged is named once", () => {
  const config = open();
  const { inputs = {}, outputs = {} } = config.files["hardware.toml"];
  inputs.pads = { type: "midi", device: "BeatStep" };
  const devices = {
    "input controller": "nanoKONTROL MIDI 1",
    "input keyboard": null,
    "input pads": null,
    "output drums": null,
    "output synth": null,
    "output other": null,
  };
  expect(outputs.synth?.type).toBe("midi_din");
  const gone = ["KeyStep (keyboard)", "BeatStep (pads, drums)", "other"];
  expect(unplugged(engine({ devices }), config)).toEqual(gone);
  expect(unplugged(null, config)).toEqual([]);
});

test("only what is late is told", () => {
  const outputs = {
    a: { rate: 12, cable: null, late: null },
    b: { rate: 900, cable: 1, late: 0.4 },
    c: { rate: 40, cable: 0.3, late: 0.01 },
  };
  expect(lateOnes({ cpu: null, outputs }, w).map(({ name }) => name)).toEqual(["b"]);
  expect(lateOnes(null, w)).toEqual([]);
});

test("a long name can be cut after a word", () => {
  expect(breakable("02_night_train").split("\u200b")).toEqual(["02_", "night_", "train"]);
});
