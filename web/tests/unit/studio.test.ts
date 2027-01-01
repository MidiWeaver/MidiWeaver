import { describe, expect, test } from "vitest";
import type { Config, Input, RouteFile, Setup } from "../../src/lib/config";
import { chain, positionNames, sceneText, studio, valueText } from "../../src/lib/studio";
import { load } from "../../src/lib/words";
import demo from "../demo.json";

const w = await load("en");
const french = await load("fr");
const config = demo as unknown as Config;

const about = ({ name, code, text }: { name: string; code: string; text: string }) =>
  [name, code, text].filter(Boolean).join(" | ");

test("a scene shows the devices, its routes and what arrives", () => {
  const { devices, groups, routes, outputs } = studio(config, "verse", w);
  expect(devices.map(({ name, port }) => [name, port])).toEqual([
    ["controller", "nanoKONTROL"],
    ["keyboard", "KeyStep"],
    [null, "wired"],
  ]);
  expect(devices.map(({ rows }) => rows.map(about))).toEqual([
    [
      "All its messages | goes nowhere",
      "filter_knob | CC 16 | channel 1",
      "chord_knob | CC 17 | channel 1",
      "kick_button | picks 2",
      "button_1 | starts verse",
      "button_2 | starts chorus",
    ],
    ["All its messages", "pedal | CC 11 | channel 1"],
    ["volume | MCP3008 0", "hold | picks 0"],
  ]);
  expect(devices[1]?.rows.map(({ icon, exclusive }) => [icon, exclusive])).toEqual([
    ["midi", null],
    ["pedal", false],
  ]);
  expect(groups.map(({ name, rows }) => [name, rows.map(({ name }) => name)])).toEqual([
    ["chord_choice", ["hold", "kick_button"]],
  ]);
  expect(routes.map((route) => [about(route), route.file, route.always])).toEqual([
    [
      "moving-filter | Three movements for one filter: a knob, a jump at each key, and a slow wave",
      "",
      false,
    ],
    ["CC | CC 74 | channel 1", "to_cc", false],
    ["Note | note 36 | channel 10", "to_note", true],
  ]);
  expect(
    outputs.map(({ name, channels }) => [
      name,
      channels.map(({ title, rows }) => [title, rows.map((row) => [about(row), row.clash])]),
    ]),
  ).toEqual([
    [
      "synth",
      [
        [
          "Channel 1",
          [
            ["CC 11 | pedal, as it is", false],
            ["CC 74 | moving-filter and to_cc", true],
          ],
        ],
        [
          "Channel as received",
          [
            ["Notes | moving-filter", false],
            ["Other messages | moving-filter", false],
          ],
        ],
      ],
    ],
    [
      "drums",
      [
        ["The whole device", [["Clock | 100 bpm", false]]],
        ["Channel 10", [["note 36 | to_note", false]]],
      ],
    ],
  ]);
});

test("a route can have several outputs, and a parameter that follows a control", () => {
  const { routes, cables } = studio(config, "chorus", w);
  const bass = routes[0];
  expect(bass?.inputs.map(({ name, kind, parameter, to }) => [name, kind, parameter, to])).toEqual([
    ["keys", "midi", false, ["keyboard"]],
    ["knob", "unipolar", false, ["volume"]],
    ["chord", "selector", true, ["chord_knob"]],
  ]);
  expect(bass?.outputs.map(({ name, to }) => [name, to])).toEqual([
    ["high", ["synth"]],
    ["low", ["drums"]],
  ]);
  expect(cables.filter(({ from }) => from === "q:3|low").map(({ to, kind }) => [to, kind])).toEqual([
    ["r:drums|3|note|-", "note"],
  ]);
});

test("without a scene, only what is always active", () => {
  const { routes, devices } = studio(config, null, w);
  expect(routes.map(({ name, always }) => [name, always])).toEqual([["Note", false]]);
  expect(devices[1]?.rows[0]?.text).toBe("goes nowhere");
});

describe("what is linked", () => {
  const drawn = studio(config, "verse", w);
  const names = (chosen: string) =>
    [...chain(drawn, chosen)].filter((node) => /^[sr]:/.test(node)).sort();

  test("a knob goes to one CC", () => {
    expect(names("s:filter_knob")).toEqual(["r:synth|1|cc|74", "s:filter_knob"]);
  });
  test("a control that also passes with the messages of its device", () => {
    expect(names("s:pedal")).toEqual([
      "r:synth|1|cc|11",
      "r:synth|1|cc|74",
      "s:keyboard",
      "s:pedal",
    ]);
  });
  test("what arrives comes from everything that has an effect on it", () => {
    expect(names("r:synth|1|cc|74")).toEqual([
      "r:synth|1|cc|74",
      "s:filter_knob",
      "s:keyboard",
      "s:pedal",
    ]);
  });
  test("a box stands for what it holds", () => {
    expect(names("x:drums")).toEqual([
      "r:drums|-|clock|-",
      "r:drums|10|note|36",
      "s:kick_button",
    ]);
    expect(names("m:1")).toContain("s:filter_knob");
  });
  test("buttons go through their group", () => {
    expect(names("s:chord_choice")).toEqual(["s:chord_choice", "s:hold", "s:kick_button"]);
  });
});

test("a scene tells what starts it and what it sends", () => {
  expect(sceneText(config, null, w)).toEqual([
    "These routes stay active whatever the scene.",
    "Sends to synth: CC 7 = 80%, CC 64 = off.",
  ]);
  expect(sceneText(config, "chorus", w)).toEqual([
    "Started by button_2.",
    "Sends to synth: bank 63/2, program 48.",
  ]);
  const by = (scene: NonNullable<Setup["controls"]>["scene"]): Config => ({
    ...config,
    files: { ...config.files, "setup.toml": { start: "a", controls: { scene } } },
  });
  const knob = by({ from: "knob", scenes: ["a", "b", "a"] });
  expect(sceneText(knob, "a", w)).toEqual(["Started by positions 0 and 2 of knob."]);
  expect(sceneText(knob, "c", w)).toEqual(["Nothing starts it."]);
  expect(sceneText(by(undefined), "a", w)).toEqual(["The first scene."]);
  expect(positionNames({ ...knob, routes: [] }, "knob")).toEqual(["a", "b", "a"]);
});

test("values are shown as their type wants", () => {
  const names = positionNames(config, "chord_knob");
  expect(names).toEqual(["major", "minor", "seventh"]);
  expect(valueText("selector", 1, names, w)).toBe("minor (1)");
  expect(valueText("selector", 5, names, w)).toBe("5");
  expect(valueText("bipolar", -0.254, [], w)).toBe("−25%");
  expect(valueText("unipolar", 1, [], french)).toBe("100\u00a0%");
  expect(valueText("on_off", false, [], w)).toBe("off");
});

/** A configuration with only these inputs and routes. */
function small(inputs: Record<string, Input>, routes: RouteFile[], locked = false): Config {
  const kinds = Object.keys(inputs).map((name) => [name, inputs[name]?.source ? "unipolar" : "midi"]);
  const hardware = { locked, inputs, outputs: { synth: { type: "midi_din" } } };
  return {
    files: { "hardware.toml": hardware, "setup.toml": { routes } },
    inputs: Object.fromEntries(kinds),
    patches: config.patches,
    routes: routes.map(() => ({ scene: null, sends: [] })),
    warnings: [],
  };
}

test("the settings of a patch are listed, with the names of the positions", () => {
  const route = { use: "chord-bass", params: { chord: 2, shape: [0, 4], name: "x" } };
  const made = small({}, [route]);
  made.files["patches/chord-bass.toml"] = config.files["patches/chord-bass.toml"] ?? {};
  expect(studio(made, null, w).routes[0]?.settings).toBe("chord seventh, shape [0,4], name x");
});

test("a finished box keeps its wiring for itself", () => {
  const made = small({ pot: { type: "adc", chip: "mcp3008", channel: 0 } }, [], true);
  const [box] = studio(made, null, w).devices;
  expect(box?.port).toBe("locked");
  expect(box?.rows[0]?.code).toBe("");
});

test("the clock comes from what sets its tempo", () => {
  const clock = { tempo: { from: "knob" }, to: "synth", play: "pad" };
  const inputs = Object.fromEntries(["knob", "pad"].map((name) => [name, { type: "adc" }]));
  const made = small(inputs, []);
  made.files["setup.toml"].clock = clock;
  const drawn = studio(made, null, w);
  const [message] = drawn.outputs[0]?.channels[0]?.rows ?? [];
  expect(message?.text).toBe("knob");
  expect([...chain(drawn, message?.id ?? "")]).toEqual([message?.id, "s:knob", "s:pad"]);
});
