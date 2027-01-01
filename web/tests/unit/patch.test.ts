import { expect, test } from "vitest";
import type { Config, Kind, PatchFile, PatchNode } from "../../src/lib/config";
import { type Doc, aboutPatch, patchesOf } from "../../src/lib/doc";
import { freshNode, lineOf, linesOf, offers, playable, readable, sideOf } from "../../src/lib/patch";
import {
  addInput,
  addLine,
  addSignal,
  bind,
  dropLine,
  dropNode,
  dropParam,
  dropPatch,
  dropPlug,
  followPatch,
  paramsFor,
  release,
  renameParam,
  renamePatch,
  renamePlug,
  routesUsing,
  setPlug,
  settle,
  waysOf,
} from "../../src/lib/patch-edit";
import { type Setting, converted, isValid, parseTime, seconds, settingsOf, write } from "../../src/lib/settings";
import demo from "../demo.json";

const config = demo as unknown as Config;
const open = (): Doc => structuredClone(config.files);
const patch = (name: string): PatchFile =>
  structuredClone(config.files[`patches/${name}.toml`] as PatchFile);
const nodeAt = (file: PatchFile, line: number, place: number) =>
  file.flows?.[line]?.through?.[place] as PatchNode;
const settingOf = (node: PatchNode, key: string, at?: number) =>
  settingsOf(node).find((setting) => setting.key === key && setting.at === at) as Setting;

test("the types along the lines", () => {
  const lines = linesOf(patch("moving-filter"));
  expect(lines.map(({ kinds }) => kinds)).toEqual([
    ["midi"],
    ["midi", "unipolar", "unipolar"],
    ["none", "unipolar", "unipolar"],
    ["unipolar", "unipolar", "midi"],
  ]);
  const chord = linesOf(patch("chord-bass"));
  expect(chord[0]?.kinds).toEqual(["midi", "note", "note", "note"]);
  for (const { state } of [...lines, ...chord]) expect(state).toBe("whole");
});

test("a line says what is wrong", () => {
  const file = patch("moving-filter");
  const state = (from: string | undefined, through: PatchNode[], to = "out") => {
    const { state, broken } = lineOf(file, { ...(from ? { from } : {}), through, to });
    return [state, broken];
  };
  const [cc, delay, lfo, envelope, arpeggiator] = [
    { node: "to_cc", cc: 1, channel: 1 },
    { node: "delay", time: "1s" },
    { node: "lfo", period: "1s" },
    { node: "envelope" },
    { node: "arpeggiator", step: "1/8" },
  ];
  const sum = { node: "sum", with: "cutoff" };
  expect(state("cutoff", [])).toEqual(["open", null]);
  expect(state("cutoff", [cc])).toEqual(["whole", null]);
  expect(state("keys", [cc])).toEqual(["broken", 0]);
  expect(state(undefined, [])).toEqual(["open", null]);
  expect(state(undefined, [lfo, cc])).toEqual(["whole", null]);
  expect(state(undefined, [cc])).toEqual(["broken", 0]);
  expect(state("nothing", [])).toEqual(["broken", null]);
  expect(state("keys", [], "nowhere")).toEqual(["broken", null]);
  // The place counts, and not only the type.
  expect(state("keys", [delay, envelope, cc])).toEqual(["whole", null]);
  expect(state("keys", [envelope, delay, cc])).toEqual(["broken", 1]);
  expect(state("cutoff", [delay, sum, cc])).toEqual(["broken", 1]);
  expect(state("keys", [arpeggiator, arpeggiator])).toEqual(["broken", 1]);
  expect(state("cutoff", [delay], "sweep")).toEqual(["broken", 0]);
  expect(state("keys", [{ node: "unheard" }])).toEqual(["broken", 0]);
});

test("only nodes that fit are offered", () => {
  const file = patch("moving-filter");
  const names = (from: string, to = "out", through: PatchNode[] = [], place = 0) => {
    const all = offers(file, { from, through, to }, place, true);
    return { ends: all.filter(({ ends }) => ends), all: all.map(({ name }) => name) };
  };
  const cc = { node: "to_cc", cc: 1, channel: 1 };
  const knob = names("cutoff");
  expect(knob.ends.map(({ name }) => name)).toEqual(["to_cc", "to_pitchbend", "to_aftertouch"]);
  expect(knob.all).toContain("range");
  expect(knob.all).not.toContain("to_note");
  expect(knob.all).not.toContain("to_duration");
  // What is after it must go on.
  const button = addInput(file, "on_off", false);
  const before = names(button, "out", [{ node: "to_note", note: 1, channel: 1 }]);
  expect(before.all).toEqual(["delay", "invert"]);
  expect(names(button).all).toContain("to_selector");
  expect(names("keys").all).toContain("arpeggiator");
  // A value can come out of a line that is complete, if nothing after it is lost.
  expect(names("keys").all).toEqual(expect.arrayContaining(["from_cc", "envelope", "lfo"]));
  const moved = names("keys", "out", [{ node: "transpose", semitones: 1 }]).all;
  for (const name of ["from_cc", "envelope", "lfo"]) expect(moved).not.toContain(name);
  expect(names("cutoff", "sweep").all).not.toContain("delay");
  // There is no note in a CC, nor after a filter that drops them.
  expect(names("cutoff", "out", [cc], 1).all).toEqual(["set_channel", "delay"]);
  const noNote = { node: "filter", except_type: ["note", "clock"] };
  expect(names("keys", "out", [noNote], 1).all).not.toContain("chord");
  expect(lineOf(file, { from: "keys", through: [noNote, { node: "envelope" }], to: "sweep" }).broken).toBe(1);
  // A calculation cannot go round in circles.
  expect(readable(file, { from: "cutoff", to: "sweep" })).toEqual(["button", "wave"]);
  file.flows?.push({ from: "sweep", to: "wave" });
  expect(readable(file, { from: "cutoff", to: "sweep" })).toEqual(["button"]);
});

test("a value comes out of messages", () => {
  const file = patch("moving-filter");
  const line = (through: PatchNode[], to = "out") => lineOf(file, { from: "keys", through, to });
  const cc = { node: "to_cc", cc: 1, channel: 1 };
  const chord = { node: "chord", intervals: [0, 7] };
  const fromCc = { node: "from_cc", cc: 1 };
  expect(line([{ node: "from_velocity" }, cc]).kinds).toEqual(["midi", "unipolar", "midi"]);
  expect(line([{ node: "from_pitchbend" }]).kinds).toEqual(["midi", "bipolar"]);
  // The notes go on beside the value of a CC, but have become that of the force.
  expect(line([fromCc, cc, chord]).state).toBe("whole");
  expect(line([{ node: "from_velocity" }, cc, chord]).broken).toBe(2);
  const knob = { from: "cutoff", through: [cc, { node: "from_note" }], to: "out" };
  expect(lineOf(file, knob).broken).toBe(1);
  // What moves comes last, and alone.
  const smooth = { node: "smooth", time: "1s" };
  expect(line([fromCc, smooth, cc]).state).toBe("whole");
  expect(line([fromCc, smooth, smooth, cc]).broken).toBe(2);
  const positions = line([fromCc, { node: "to_selector", positions: 3 }]);
  expect([positions.kinds.at(-1), positions.sizes.at(-1)]).toEqual(["selector", 3]);
  expect(["to_cc", "from_cc", "invert"].map(sideOf)).toEqual(["before", "after", null]);
});

test("a button goes to the next choice, and a knob to the one where it is", () => {
  const made = (kind: Kind) => freshNode("to_selector", kind, null, [], true);
  expect(made("on_off")).toEqual({ node: "to_selector", positions: 4, mode: "next" });
  expect(made("unipolar")).toEqual({ node: "to_selector", positions: 4 });
  expect(made("on_off").mode).not.toBe(made("bipolar").mode);
});

test("a threshold stays within the travel", () => {
  const node = { node: "to_on_off" };
  const [threshold] = settingsOf(node, "unipolar");
  expect([threshold?.min, settingsOf(node, "bipolar")[0]?.min]).toEqual([0, -1]);
  expect([0.9, 1.1, -0.1].map((value) => isValid(threshold as Setting, value))).toEqual([true, false, false]);
});

test("a setting takes a parameter, then its value again", () => {
  const file = patch("chord-bass");
  const before = structuredClone(file);
  const transpose = nodeAt(file, 1, 1);
  const semitones = settingOf(transpose, "semitones");
  expect(waysOf(semitones)).toEqual(["live", "once"]);
  expect(bind(file, transpose, semitones, "live")).toBe("semitones");
  expect(transpose.semitones).toBe("$semitones");
  expect(file.params?.semitones).toEqual({ type: "selector", options: [-24, -12, 0], default: 1 });
  release(file, transpose, semitones);
  expect(file).toEqual(before);
  bind(file, transpose, semitones, "once");
  expect(file.params?.semitones).toEqual({ type: "semitones", default: -12 });
  // The same one for another node.
  const chord = nodeAt(file, 0, 1);
  expect(paramsFor(file, { to: "high" }, settingOf(chord, "intervals"))).toEqual(["chord"]);
  expect(paramsFor(file, { to: "high" }, semitones)).toEqual(["semitones"]);
  dropParam(file, "semitones");
  expect(file).toEqual(before);
  // It goes with the only node that uses it.
  bind(file, transpose, semitones, "live");
  dropNode(file, 1, 1);
  expect(Object.keys(file.params ?? {})).toEqual(["chord"]);
});

test("a knob goes through all the values of a duration", () => {
  const file = patch("moving-filter");
  const envelope = nodeAt(file, 1, 0);
  const decay = settingOf(envelope, "decay");
  bind(file, envelope, decay, "travel");
  settle(file);
  expect(file.inputs?.knob).toEqual({ type: "unipolar", optional: true });
  expect(file.flows?.at(-1)).toEqual({
    from: "knob",
    through: [{ node: "to_duration", out: ["60ms", "1500ms"] }],
    to: "$decay",
  });
  expect(linesOf(file).every(({ state }) => state === "whole")).toBe(true);
  release(file, envelope, decay);
  expect(envelope.decay).toBe("300ms");
  // The line that set it has no use.
  expect(file.flows).toHaveLength(4);
});

test("what is usual is not written", () => {
  const node: PatchNode = { node: "split", below: 60 };
  write(node, settingOf(node, "below"), 128);
  expect(node).toEqual({ node: "split", first: 0 });
  const envelope: PatchNode = { node: "envelope", sustain: 0.5 };
  write(envelope, settingOf(envelope, "sustain"), 1);
  expect(envelope).toEqual({ node: "envelope" });
});

test("a signal has the type of what goes to it", () => {
  const file = patch("moving-filter");
  const name = addSignal(file);
  addLine(file, { from: "keys", to: name });
  settle(file);
  expect(file.signals?.[name]).toBe("midi");
  addInput(file, "selector", false);
  file.flows?.splice(-1, 1, { from: "choice", through: [{ node: "invert" }], to: name });
  settle(file);
  expect(file.signals?.[name]).toEqual({ type: "selector", positions: 8 });
  dropLine(file, 4);
  settle(file);
  expect(Object.keys(file.signals ?? {})).toEqual(["sweep", "wave"]);
});

test("what depended on something goes with it", () => {
  const file = patch("moving-filter");
  dropLine(file, 1);
  expect(nodeAt(file, 2, 0).with).toEqual(["wave"]);
  dropPlug(file, "inputs", "cutoff");
  settle(file);
  // The wave is left alone, and still valid.
  expect(file.flows).toEqual([
    { from: "keys", to: "out" },
    config.files["patches/moving-filter.toml"]?.flows?.[2],
  ]);
  expect(file.inputs).toEqual({ keys: "midi" });
  dropPlug(file, "outputs", "out");
  expect(file.flows).toHaveLength(1);
});

test("the routes follow a new name", () => {
  const doc = open();
  renamePlug(doc, "moving-filter", "cutoff", "main");
  renamePlug(doc, "moving-filter", "sweep", "jump");
  const file = doc["patches/moving-filter.toml"] as PatchFile;
  expect(file.flows?.[3]?.from).toBe("main");
  expect(nodeAt(file, 3, 0).with).toEqual(["jump", "wave"]);
  expect(routesUsing(doc, "moving-filter")[0]?.route.inputs).toEqual({
    keys: "keyboard",
    main: "filter_knob",
  });
  renameParam(doc, "chord-bass", "chord", "kind");
  expect(nodeAt(doc["patches/chord-bass.toml"] as PatchFile, 0, 1).intervals).toBe("$kind");
  expect(routesUsing(doc, "chord-bass")[0]?.route.params).toEqual({ kind: "chord_knob" });
  renamePatch(doc, "moving-filter", "sweeps");
  expect(patchesOf(doc)).toEqual(["chord-bass", "sweeps"]);
  expect(routesUsing(doc, "sweeps")).toHaveLength(1);
  dropPatch(doc, "sweeps");
  expect(doc["setup.toml"].scenes?.verse?.routes?.map(({ use }) => use)).toEqual(["to_cc"]);
});

test("a route names the input once there are two", () => {
  const doc = open();
  const file: PatchFile = { inputs: { keys: "midi" }, outputs: { out: "midi" }, flows: [] };
  doc["patches/new.toml"] = file;
  const route = { use: "new", from: "keyboard", to: "synth", params: { gone: 1 } };
  doc["setup.toml"].routes = [route];
  const before = structuredClone(file);
  addInput(file, "unipolar", true);
  followPatch(doc, "new", before);
  expect(route).toEqual({ use: "new", inputs: { keys: "keyboard" }, to: "synth" });
  expect(aboutPatch(doc, "new", config)?.inputs.knob).toEqual({
    type: "unipolar",
    optional: true,
    positions: null,
  });
  const after = structuredClone(file);
  dropPlug(file, "inputs", "keys");
  followPatch(doc, "new", after);
  expect(route).toEqual({ use: "new", to: "synth" });
});

test("an input keeps its shortest form", () => {
  const file = patch("moving-filter");
  setPlug(file, "inputs", "cutoff", { type: "selector", positions: 3, names: ["a"] });
  const cutoff = () => file.inputs?.cutoff;
  expect(cutoff()).toEqual({ type: "selector", positions: 3, names: ["a", "1", "2"] });
  setPlug(file, "inputs", "cutoff", { type: "unipolar", optional: true });
  expect(cutoff()).toEqual({ type: "unipolar", optional: true });
  setPlug(file, "inputs", "cutoff", { optional: false });
  expect(cutoff()).toBe("unipolar");
});

test("an unfinished patch can be tried", () => {
  const file = patch("moving-filter");
  const whole = playable(file);
  expect(whole?.places).toEqual([0, 1, 2, 3]);
  // The sum has no end, and the wave gives something else.
  file.flows?.[3]?.through?.pop();
  file.flows?.[2]?.through?.push({ node: "to_note", note: 1, channel: 1 });
  const tried = playable(file);
  expect(tried?.places).toEqual([0, 1, 2]);
  expect(tried?.file.flows?.[2]?.to).toBe("trial-2");
  expect(tried?.file.flows?.[2]?.through).toHaveLength(2);
  // What nothing reads goes to an output of its own.
  expect(tried?.file.flows?.slice(3)).toEqual(
    ["sweep", "trial-2"].map((from) => ({
      from,
      through: [{ node: "to_cc", cc: 1, channel: 1 }],
      to: "trial",
    })),
  );
  expect(tried?.file.signals).toEqual({ sweep: "unipolar", "trial-2": "unipolar" });
  expect(playable({ outputs: { out: "midi" }, flows: [] })).toBeNull();
});

test("durations", () => {
  const time = (text: string) => parseTime(text) as NonNullable<ReturnType<typeof parseTime>>;
  expect(seconds(time("1/8t"))).toBeCloseTo(1 / 6);
  expect(seconds(time("4Hz"))).toBe(0.25);
  expect(converted(time("250ms"), "Hz")).toBe("4Hz");
  expect(converted(time("250ms"), "note")).toBe("1/8");
  expect(converted(time("1/4"), "ms")).toBe("500ms");
  expect(converted(time("0ms"), "bpm")).toBe("1bpm");
  for (const wrong of ["", "1", "ms", "-1ms", "1/3", 4, "1.2.3s"]) expect(parseTime(wrong)).toBeNull();
});

test("a new node has no value that the tempo would need, without a tempo", () => {
  expect(freshNode("arpeggiator", "midi", null, [], false).step).toBe("150ms");
});
