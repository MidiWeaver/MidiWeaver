import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import type { Config, Input } from "../../src/lib/config";
import { areClicks, learned, makeEndless, makePlain, read } from "../../src/lib/control";
import {
  type Doc,
  add,
  brokenUses,
  canWait,
  ccReads,
  choicesOf,
  cleanName,
  freeName,
  keepBoth,
  kindOf,
  readAs,
  remove,
  rename,
  unlink,
  usesOf,
} from "../../src/lib/doc";
import demo from "../demo.json";

const config = demo as unknown as Config;
const open = (): Doc => structuredClone(config.files);
const inputs = (doc: Doc) => doc["hardware.toml"].inputs ?? {};
const uses = (doc: Doc, name: string, side: "inputs" | "outputs" = "inputs") =>
  usesOf(doc, name, side, config).map(({ scene, what, patch, at }) =>
    [scene, what, patch, at].filter((part) => part !== undefined && part !== null).join(" "),
  );

test("the types are those of the server", () => {
  const doc = open();
  for (const [name, input] of Object.entries(inputs(doc))) {
    expect([name, kindOf(input)]).toEqual([name, config.inputs[name]]);
  }
});

test("a CC reads as the documentation says", () => {
  const text = readFileSync("../docs/reference/midi-messages.md", "utf8");
  const rows = text.split("| CC | Name |")[1]?.split("\n").slice(2) ?? [];
  let count = 0;
  for (const row of rows.slice(0, rows.findIndex((row) => !row.startsWith("|")))) {
    const cells = row.split("|").map((cell) => cell.trim());
    const [first = 0, last = first] = (cells[1] ?? "").split("..").map(Number);
    for (let cc = first; cc <= last; cc++, count++) {
      expect([cc, `\`${ccReads(cc)}\``.replace("`null`", "none")]).toEqual([cc, cells[4]]);
    }
  }
  expect(count).toBe(128);
});

test("every use of a name is found", () => {
  const doc = open();
  expect(uses(doc, "keyboard")).toEqual([
    "verse route moving-filter keys",
    "chorus route chord-bass keys",
  ]);
  expect(uses(doc, "chord_knob")).toEqual(["chorus route chord-bass chord"]);
  expect(uses(doc, "button_1")).toEqual(["scene verse"]);
  expect(uses(doc, "kick_button")).toEqual(["route to_note in", "group chord_choice"]);
  expect(uses(doc, "drums", "outputs")).toEqual([
    "route to_note out",
    "chorus route chord-bass low",
    "clock",
  ]);
  expect(choicesOf(doc, "chord_knob", config)).toEqual({
    names: ["major", "minor", "seventh"],
    size: 3,
  });
});

test("a new name goes everywhere", () => {
  const doc = open();
  const setup = doc["setup.toml"];
  const names = [
    ["controller", "desk"],
    ["filter_knob", "cutoff"],
    ["chord_knob", "chords"],
    ["kick_button", "kick"],
    ["button_2", "next"],
  ];
  for (const [from = "", to = ""] of names) rename(doc, from, to, "inputs", config);
  doc["hardware.toml"].live = "kick";
  rename(doc, "drums", "box", "outputs", config);
  setup.clock = { tempo: { from: "cutoff" }, play: "kick", to: "box" };
  rename(doc, "cutoff", "speed", "inputs", config);
  rename(doc, "kick", "start", "inputs", config);
  for (const all of [doc["hardware.toml"].inputs, doc["hardware.toml"].outputs]) {
    // They are not names, but look like them.
    for (const each of Object.values(all ?? {})) delete each.icon;
  }
  const text = JSON.stringify(doc);
  for (const [from] of [...names, ["drums"]]) expect(text).not.toContain(`"${from}"`);
  expect(Object.keys(inputs(doc)).slice(0, 4)).toEqual(["desk", "speed", "chords", "start"]);
  expect(inputs(doc).speed?.source).toBe("desk");
  expect(doc["hardware.toml"].live).toBe("start");
  expect(setup.selectors).toEqual({ chord_choice: { hold: 0, start: 2 } });
  expect(setup.controls).toEqual({ scene: { verse: "button_1", chorus: "next" } });
  expect(setup.clock).toEqual({ tempo: { from: "speed" }, play: "start", to: "box" });
});

test("what is deleted leaves nothing behind", () => {
  const doc = open();
  const setup = doc["setup.toml"];
  setup.clock = { tempo: { from: "filter_knob", default: "90bpm" }, play: "button_1", to: ["drums"] };
  doc["hardware.toml"].panic = "hold";
  doc["hardware.toml"].live = "hold";
  remove(doc, "controller", "inputs", config);
  expect(Object.keys(inputs(doc))).toEqual(["keyboard", "pedal", "volume", "hold"]);
  // These routes needed it.
  expect(setup.routes).toBeUndefined();
  expect(setup.scenes?.verse?.routes?.map(({ use }) => use)).toEqual(["to_cc"]);
  // The chord has a default, and this route goes on.
  const [chords, ...others] = setup.scenes?.chorus?.routes ?? [];
  expect([chords?.use, chords?.params, others]).toEqual(["chord-bass", undefined, []]);
  expect(setup.controls).toBeUndefined();
  expect(setup.selectors).toEqual({ chord_choice: { hold: 0 } });
  expect(setup.clock).toEqual({ tempo: "90bpm", to: ["drums"] });
  remove(doc, "hold", "inputs", config);
  expect(setup.selectors).toBeUndefined();
  expect(doc["hardware.toml"].panic).toBeUndefined();
  expect(doc["hardware.toml"].live).toBeUndefined();
  remove(doc, "synth", "outputs", config);
  remove(doc, "drums", "outputs", config);
  expect(setup.send).toBeUndefined();
  expect(setup.scenes).toEqual({ verse: {}, chorus: {} });
  expect(setup.clock).toEqual({ tempo: "90bpm" });
});

test("in a list, only the one that goes is taken out", () => {
  const doc = open();
  const route = { from: ["controller", "keyboard"], to: ["synth", "drums"] };
  doc["setup.toml"].routes = [route];
  unlink(doc, "controller", "inputs", config);
  unlink(doc, "drums", "outputs", config);
  expect(doc["setup.toml"].routes).toEqual([{ from: ["keyboard"], to: ["synth"] }]);
});

test("another reading breaks the links that cannot take it", () => {
  const doc = open();
  const knob = inputs(doc).filter_knob as Input;
  const was = structuredClone(knob);
  readAs(knob, "selector");
  expect(brokenUses(doc, "filter_knob", config).map(({ needs }) => needs)).toEqual(["unipolar"]);
  keepBoth(doc, "filter_knob", was, "filter_knob_2");
  expect(brokenUses(doc, "filter_knob", config)).toEqual([]);
  expect(Object.keys(inputs(doc)).slice(1, 3)).toEqual(["filter_knob", "filter_knob_2"]);
  expect(inputs(doc).filter_knob_2?.as).toBe("selector");
  // What is usual is not written, and a switch can be a value.
  readAs(knob, "unipolar");
  expect(knob.as).toBeUndefined();
  readAs(inputs(doc).filter_knob as Input, "on_off");
  expect(brokenUses(doc, "filter_knob", config)).toEqual([]);
});

test("a setting that no longer applies is taken out", () => {
  const knob: Input = { type: "cc", cc: 1, pickup: true };
  readAs(knob, "on_off");
  expect(knob).toEqual({ type: "cc", cc: 1, as: "on_off" });
  const pad: Input = { type: "note", note: 1, as: "unipolar", release: "zero" };
  readAs(pad, "on_off");
  expect(pad).toEqual({ type: "note", note: 1 });
  // Only a knob can wait for the value in use.
  expect([{ type: "cc", cc: 1 }, { type: "pitchbend" }, { type: "adc" }].map(canWait)).toEqual([
    true,
    false,
    true,
  ]);
});

test("a name is free, and suits the files", () => {
  const doc = open();
  expect(freeName(doc, "hold", "inputs")).toBe("hold_2");
  expect(freeName(doc, "chord_choice", "inputs")).toBe("chord_choice_2");
  expect(freeName(doc, "hold", "outputs")).toBe("hold");
  expect(cleanName("Boîte à rythmes")).toBe("Boite_a_rythmes");
  add(doc, "knob", "inputs", { type: "cc", source: "controller", channel: 1, cc: 1 });
  expect(Object.keys(inputs(doc)).indexOf("knob")).toBe(6);
});

test("a control is learned from its message", () => {
  const cc = { type: "cc", channel: 1, cc: 20, value: 0 };
  const knob = { type: "cc", source: "desk", channel: 1, cc: 20, exclusive: true };
  expect(learned("desk", cc)).toEqual(knob);
  const pad = { type: "note", channel: 10, note: 36, value: 90 };
  expect(learned("desk", pad)?.note).toBe(36);
  // A release, a command, or a contact.
  expect(learned("desk", { ...pad, value: 0 })).toBe(null);
  expect(learned("desk", { ...cc, cc: 123 })).toBe(null);
  expect(learned("desk", { type: "pin", pin: 5 })).toBe(null);
});

test("an endless encoder loses what is for a knob", () => {
  const knob: Input = { type: "cc", cc: 64, pickup: true, toggle: true };
  makeEndless(knob, 65, 63);
  expect(knob).toEqual({ type: "cc", cc: 64, right: 65, left: 63, as: "unipolar" });
  makePlain(knob);
  expect(knob).toEqual({ type: "cc", cc: 64, as: "unipolar" });
  expect([areClicks(1, 127), areClicks(1, 65), areClicks(65, 127)]).toEqual([true, true, false]);
});

test.each<[Input, number | boolean, number | null]>([
  [{ type: "cc", cc: 1 }, 127, 1],
  [{ type: "cc", cc: 10 }, 64, 0],
  [{ type: "cc", cc: 10 }, 0, -1],
  [{ type: "cc", cc: 10 }, 127, 1],
  [{ type: "cc", cc: 64 }, 63, 0],
  [{ type: "cc", cc: 1, as: "selector" }, 64, 2],
  [{ type: "note", note: 1 }, 1, 1],
  [{ type: "pitchbend" }, -8192, -1],
  [{ type: "pitchbend" }, 8191, 1],
  [{ type: "pitchbend" }, 0, 0],
  [{ type: "program" }, 3, 3],
  [{ type: "program" }, 4, null],
  [{ type: "adc" }, 1023, 1],
  [{ type: "adc", as: "selector" }, 300, 1],
  [{ type: "switch" }, true, 1],
  [{ type: "encoder" }, 1, null],
])("%j reads %j as %j", (input, value, expected) => {
  expect(read(input, value, 4)?.value ?? null).toBe(expected);
});
