import { describe, expect, test } from "vitest";
import {
  bpmOf,
  countingPatches,
  modeOf,
  restingTempo,
  setFollowers,
  setMode,
  tapped,
} from "../../src/lib/clock";
import type { Config } from "../../src/lib/config";
import type { Doc } from "../../src/lib/doc";
import { Sends, drafted, holes } from "../../src/lib/drafted";
import * as r from "../../src/lib/routes";
import * as s from "../../src/lib/scenes";
import demo from "../demo.json";

const config = demo as unknown as Config;
const fresh = (): Doc => structuredClone(config.files);
const setupOf = (doc: Doc) => doc["setup.toml"];
const route = (doc: Doc, scene: string | null, at: number) => {
  const found = r.routeAt(doc, { scene, at });
  if (!found) throw new Error(`no route ${at}`);
  return found;
};

describe("routes", () => {
  test("a control goes where it fits", () => {
    const doc = fresh();
    const fits = (kind: Parameters<typeof r.patchesFor>[1]) => r.patchesFor(doc, kind, config);
    expect(fits("unipolar")).toEqual(["to_cc", "chord-bass", "moving-filter"]);
    expect(fits("bipolar")).toEqual([]);
    expect(fits("selector")).toEqual(["chord-bass"]);
    expect(fits("on_off")).toEqual(["to_cc", "to_note", "chord-bass", "moving-filter"]);
    expect(r.entryOf(doc, "chord-bass", "selector", config)).toEqual({ what: "params", name: "chord" });
  });

  test("a new route is written as one reads it", () => {
    const doc = fresh();
    const made = (use: string, from: string | null, to: string | null) =>
      JSON.stringify(r.newRoute(doc, use, from, to, config));
    expect(made("thru", "keyboard", "synth")).toBe('{"from":"keyboard","to":"synth"}');
    expect(made("to_cc", "pedal", "synth")).toBe(
      '{"from":"pedal","use":"to_cc","params":{"cc":11,"channel":1},"to":"synth"}',
    );
    expect(made("to_note", "hold", "drums")).toBe(
      '{"from":"hold","use":"to_note","params":{"note":36,"channel":10},"to":"drums"}',
    );
    expect(made("chord-bass", "chord_knob", null)).toBe(
      '{"use":"chord-bass","params":{"chord":"chord_knob"}}',
    );
    expect(made("moving-filter", "keyboard", "synth")).toBe(
      '{"use":"moving-filter","inputs":{"keys":"keyboard"},"to":"synth"}',
    );
    const place = r.addRoute(doc, "verse", r.newRoute(doc, "moving-filter", "keyboard", null, config));
    expect(place).toEqual({ scene: "verse", at: 2 });
    expect(r.missing(doc, route(doc, "verse", 2), config)).toEqual(["cutoff", "out"]);
    expect(holes(doc, config)).toBe(2);
    r.dropRoute(doc, { scene: "verse", at: 2 });
    expect(doc).toEqual(config.files);
  });

  test("links are added and removed", () => {
    const doc = fresh();
    const filter = route(doc, "verse", 0);
    // It is combined with others there: it takes a single control.
    r.plugIn(doc, filter, "inputs", "cutoff", "pedal", config);
    expect(filter.inputs?.cutoff).toBe("pedal");
    r.plugIn(doc, filter, "inputs", "keys", "controller", config);
    r.plugIn(doc, filter, "inputs", "keys", "controller", config);
    expect(filter.inputs?.keys).toEqual(["keyboard", "controller"]);
    r.plugOut(doc, filter, "out", "drums", config);
    expect(filter.to).toEqual(["synth", "drums"]);
    r.setEnd(doc, filter, "outputs", "out", [], config);
    r.setEnd(doc, filter, "inputs", "cutoff", [], config);
    expect(filter).toEqual({ use: "moving-filter", inputs: { keys: ["keyboard", "controller"] } });
    const cc = route(doc, "verse", 1);
    r.plugIn(doc, cc, "inputs", "in", "volume", config);
    expect(cc.from).toEqual(["pedal", "volume"]);
    const chords = route(doc, "chorus", 0);
    expect(r.followedBy(doc, chords, "chord")).toBe("chord_knob");
    r.setParam(chords, "chord", 2);
    expect(r.followedBy(doc, chords, "chord")).toBeNull();
    r.setParam(chords, "chord", undefined);
    expect(chords.params).toBeUndefined();
  });

  test("buttons choose together", () => {
    const doc = fresh();
    expect(r.buttonsOf(doc)).toEqual(["kick_button", "button_1", "button_2", "hold"]);
    r.addButton(doc, "chord_choice", "button_1", 4);
    r.addButton(doc, "chord_choice", "button_2", 2);
    expect(setupOf(doc).selectors?.chord_choice).toEqual({
      hold: 0,
      kick_button: 2,
      button_1: 1,
      button_2: 1,
    });
    expect(r.addGroup(doc, "chord_choice")).toBe("chord_choice_2");
    expect(holes(doc, config)).toBe(1);
    const chords = route(doc, "chorus", 0);
    r.setParam(chords, "chord", "chord_choice");
    r.renameGroup(doc, "chord_choice", "chords", config);
    expect(chords.params).toEqual({ chord: "chords" });
    expect(Object.keys(setupOf(doc).selectors ?? {})).toEqual(["chords", "chord_choice_2"]);
    r.dropGroup(doc, "chords", config);
    r.dropGroup(doc, "chord_choice_2", config);
    expect(chords.params).toBeUndefined();
    expect(setupOf(doc).selectors).toBeUndefined();
  });
});

describe("the draft that is drawn", () => {
  test("without a change, it is the configuration", () => {
    const sends = new Sends();
    sends.learn(config);
    const drawn = drafted(fresh(), config, sends);
    expect(drawn.inputs).toEqual(config.inputs);
    expect(drawn.routes.map(({ sends }) => sends)).toEqual(config.routes.map(({ sends }) => sends));
    expect(Object.keys(drawn.patches).sort()).toEqual(Object.keys(config.patches).sort());
  });

  test("a route that is not known yet sends as its patch does elsewhere", () => {
    const sends = new Sends();
    sends.learn(config);
    const doc = fresh();
    for (const [use, from] of [["to_cc", "volume"], ["moving-filter", "keyboard"]] as const) {
      r.addRoute(doc, null, r.newRoute(doc, use, from, "synth", config));
    }
    const { routes } = drafted(doc, config, sends);
    expect(routes[1]?.sends).toEqual([
      { port: "out", channel: 1, type: "cc", number: 7, reads: ["in", "cc", "channel"] },
    ]);
    expect(routes[2]?.sends).toEqual(config.routes[1]?.sends);
    expect(drafted(doc, config, new Sends()).routes[2]?.sends.map(({ type }) => type)).toEqual(["other"]);
  });
});

describe("scenes", () => {
  test("a scene is added, renamed and deleted", () => {
    const doc = fresh();
    const setup = setupOf(doc);
    s.addScene(doc, "bridge", null);
    expect(holes(doc, config)).toBe(1);
    s.addScene(doc, "solo", "verse");
    expect(setup.scenes?.solo).toEqual(setup.scenes?.verse);
    expect(setup.start).toBe("verse");
    s.renameScene(doc, "verse", "intro");
    expect([setup.start, s.launchOf(setup)]).toEqual([
      "intro",
      { one: false, of: { intro: "button_1", chorus: "button_2" } },
    ]);
    for (const name of ["from", "scenes", "intro"]) expect(s.isSceneFree(setup, name)).toBe(false);
    s.dropScene(doc, "intro");
    expect([setup.start, s.launchOf(setup)]).toEqual([
      Object.keys(setup.scenes ?? {})[0],
      { one: false, of: { chorus: "button_2" } },
    ]);
    for (const name of Object.keys(setup.scenes ?? {})) s.dropScene(doc, name);
    expect([setup.scenes, setup.start, setup.controls]).toEqual([undefined, undefined, undefined]);
    s.addScene(doc, "first", null);
    expect(setup.start).toBe("first");
  });

  test("a button starts one scene, or a control all of them", () => {
    const doc = fresh();
    const setup = setupOf(doc);
    s.setButton(doc, "chorus", "button_1");
    expect(s.launchOf(setup)).toEqual({ one: false, of: { chorus: "button_1" } });
    s.setButton(doc, "chorus", null);
    expect(setup.controls).toBeUndefined();
    s.setOne(doc, true);
    expect(holes(doc, config)).toBe(1);
    s.setPicker(doc, { from: "chord_knob" });
    s.renameScene(doc, "chorus", "end");
    expect(setup.controls?.scene).toEqual({ from: "chord_knob", scenes: ["verse", "end"] });
    s.dropScene(doc, "verse");
    expect(setup.controls?.scene).toEqual({ from: "chord_knob", scenes: ["end", "end"] });
    s.setOne(doc, false);
    expect(setup.controls).toBeUndefined();
  });

  test("a scene says what others leave", () => {
    const doc = fresh();
    const setup = setupOf(doc);
    expect(s.leftBy(setup, "verse")).toEqual([]);
    s.setSends(doc, "chorus", [{ to: ["synth", "drums"], channel: 1, program: 4, cc: { 7: 0.5 } }]);
    const left = s.leftBy(setup, "verse");
    expect(left.map(({ to, cc, by }) => [to, cc, by])).toEqual([
      ["synth", "7", ["chorus"]],
      ["drums", null, ["chorus"]],
      ["drums", "7", ["chorus"]],
    ]);
    for (const each of left) s.sendToo(doc, "verse", each);
    expect(setup.scenes?.verse?.send).toEqual([
      { to: "synth", channel: 1, program: 12, cc: { 7: 0.5 } },
      { to: "drums", channel: 1, program: 4, cc: { 7: 0.5 } },
    ]);
    expect(s.leftBy(setup, "verse")).toEqual([]);
    s.setSends(doc, null, [{ to: "synth", channel: 1, cc: {} }]);
    expect(holes(doc, config)).toBe(1);
  });
});

describe("the tempo", () => {
  test("it is given in four ways", () => {
    const doc = fresh();
    const setup = setupOf(doc);
    expect([modeOf(setup), restingTempo(setup)]).toEqual(["fixed", 100]);
    setMode(doc, "knob", "volume");
    expect(setup.clock).toEqual({
      tempo: { from: "volume", out: ["60bpm", "180bpm"], default: "100bpm" },
      to: ["drums"],
    });
    setMode(doc, "device", "keyboard");
    expect(setup.clock).toEqual({ tempo: "100bpm", from: "keyboard", to: ["drums"] });
    setFollowers(doc, []);
    expect(setup.clock?.to).toBeUndefined();
    setMode(doc, "none");
    expect(modeOf(setup)).toBe("none");
    expect([bpmOf("500ms"), bpmOf("2Hz"), bpmOf("90bpm"), bpmOf(undefined)]).toEqual([120, 120, 90, 120]);
  });

  test("the patches that count in beats need it", () => {
    const doc = fresh();
    expect(countingPatches(doc)).toEqual([]);
    doc["patches/moving-filter.toml"]?.flows?.push({ from: "keys", through: [{ node: "delay", time: "1/8t" }], to: "out" });
    expect(countingPatches(doc)).toEqual(["moving-filter"]);
  });

  test("it can be tapped", () => {
    expect(tapped([0, 500])).toBeNull();
    expect(tapped([0, 500, 1000])).toBe(120);
    expect(tapped([0, 10, 20])).toBe(300);
  });
});
