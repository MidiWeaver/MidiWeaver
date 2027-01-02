import { expect, test } from "vitest";
import { type Block, type Noted, type Wanted, add, gapText, heldText, hold, linesOf, textOf } from "../../src/lib/log";
import { load } from "../../src/lib/words";

const w = await load("en");
const ALL: Wanted = {
  devices: ["input keys", "input desk", "pi", "output synth", "output drums"],
  hidden: [],
  channel: null,
};
const note = (at: number, note: number, value: number, more: Noted | object): Noted => ({
  type: "note", channel: 1, note, value, at, ...more,
});
const cc = (at: number, cc: number, value: number, more: object): Noted => ({
  type: "cc", channel: 1, cc, value, at, ...more,
});
const keys = { from: "keys" };
const synth = { to: "synth", follows: true };
/** In short, the newest first. */
const shown = (blocks: readonly Block[], wanted = ALL) =>
  linesOf(blocks, wanted, w).map((line) =>
    [
      line.follows ? ">" : "",
      line.by,
      line.to ?? line.from,
      line.word,
      line.code,
      line.value,
      line.more,
    ].filter(Boolean).join(" "),
  );

test("what is sent is under what made it go out", () => {
  const chord = (at: number, value: number) => [
    note(at, 60, value, keys),
    ...[60, 64, 67].map((each) => note(at, each, value, synth)),
  ];
  const blocks = add([], [...chord(1, 100), ...chord(1.5, 0)]);
  expect(shown(blocks)).toEqual([
    "keys Note off C3",
    "> synth Note off C3 E3 G3",
    "keys Note on C3 velocity 100",
    "> synth Note on C3 E3 G3 velocity 100",
  ]);
  const lines = linesOf(blocks, ALL, w);
  expect(lines.map(({ gap }) => gap)).toEqual([0.5, null, null, null]);
  expect(lines.map(({ dim }) => dim)).toEqual([true, true, false, false]);
  // Alone, it follows nothing that one can see.
  expect(shown(blocks, { ...ALL, devices: ["output synth"] })).toEqual([
    "synth Note off C3 E3 G3",
    "synth Note on C3 E3 G3 velocity 100",
  ]);
});

test("a movement stays on one line, until something else", () => {
  const move = (at: number, from: number) => [
    cc(at, 1, from, { from: "desk" }),
    cc(at, 74, from + 10, synth),
  ];
  let blocks = add([], [...move(1, 40), ...move(1.1, 20)]);
  // It comes in several times, with another one at the same time.
  blocks = add(blocks, [cc(1.15, 2, 5, { from: "desk" }), ...move(1.2, 60), cc(1.25, 2, 6, { from: "desk" })]);
  expect(shown(blocks)).toEqual([
    "desk CC 2 5 → 6 2 messages",
    "desk CC 1 40 → 60 3 messages",
    "> synth CC 74 50 → 70 3 messages",
  ]);
  const [, , sent] = linesOf(blocks, ALL, w);
  expect(sent?.bar?.left).toBeCloseTo((30 / 127) * 100);
  expect(sent?.bar?.width).toBeCloseTo((40 / 127) * 100);
  blocks = add(blocks, [note(1.3, 60, 100, keys), ...move(1.4, 61)]);
  expect(shown(blocks).slice(0, 3)).toEqual(["desk CC 1 61", "> synth CC 74 71", "keys Note on C3 velocity 100"]);
  // The same after a rest.
  expect(shown(add(blocks, move(3, 1)))[0]).toBe("desk CC 1 1");
});

test("a control that does more than move is not a movement", () => {
  const press = (at: number, value: number) => [
    cc(at, 1, value, { from: "desk" }),
    note(at, 36, value, { to: "drums", follows: true }),
  ];
  expect(shown(add([], [...press(1, 127), ...press(1.1, 0)]))).toEqual([
    "desk CC 1 0",
    "> drums Note off C1",
    "desk CC 1 127",
    "> drums Note on C1 velocity 127",
  ]);
});

test("what comes later says why", () => {
  const by = (cause: string, more = {}) => ({ to: "synth", by: cause, ...more });
  const blocks = add([], [
    note(1, 60, 50, by("delay")),
    note(1, 64, 50, by("delay")),
    cc(2, 7, 1, by("scene", { scene: "chorus" })),
    cc(2, 10, 1, by("scene", { scene: "chorus" })),
    cc(3, 74, 1, by("lfo")),
    cc(3.1, 74, 9, by("lfo")),
    note(4, 60, 0, by("panic")),
    cc(4, 64, 0, by("panic")),
    note(5, 60, 1, { to: "drums", lost: true }),
    cc(6, 1, 1, { to: "drums", lost: true, by: "connected" }),
    { type: "loaded", at: 7 },
    { type: "missed", value: 12, at: 7 },
  ]);
  expect(shown(blocks)).toEqual([
    "12 messages not shown",
    "Configuration reloaded",
    "by the connection drums CC 1 1 not sent",
    "drums Note on C3 velocity 1 not sent",
    "synth Panic 2 messages",
    "by LFO synth CC 74 1 → 9 2 messages",
    "by the scene chorus synth CC 7 1",
    "by the scene chorus synth CC 10 1",
    "by Delay synth Note on C3 E3 velocity 50",
  ]);
  expect(linesOf(blocks, ALL, w)[4]?.details).toEqual(["Note off C3", "CC 64 = 0"]);
});

test("the controls wired to the Pi are those of one device", () => {
  const blocks = add([], [
    { type: "adc", value: 0, at: 1, from: "knob" },
    { type: "adc", value: 1023, at: 1.1, from: "knob" },
    { type: "switch", value: true, at: 2, from: "button" },
    { type: "encoder", value: 1, at: 3, from: "wheel" },
    { type: "encoder", value: -3, at: 3.1, from: "wheel" },
  ]);
  expect(shown(blocks)).toEqual(["pi wheel −2", "pi button on", "pi knob 0% → 100%"]);
  expect(shown(blocks, { ...ALL, devices: ["input keys"] })).toEqual([]);
});

test("the filters leave something out", () => {
  const blocks = add([], [
    note(1, 60, 1, keys),
    { type: "pitchbend", value: -8192, channel: 2, at: 2, ...keys },
    { type: "pressure", note: 60, value: 3, channel: 2, at: 3, ...keys },
    { type: "sysex", value: 1, at: 4, ...keys },
    { type: "missed", value: 1, at: 5 },
  ]);
  expect(shown(blocks, { ...ALL, hidden: ["bend"] })).toHaveLength(3);
  expect(shown(blocks, { ...ALL, channel: 2 })).toEqual([
    "1 message not shown",
    "keys Aftertouch of a key C3 3",
    "keys Pitch bend −8192",
  ]);
  expect(shown(blocks, { ...ALL, hidden: ["system"] })[0]).toBe("1 message not shown");
});

test("only what changes is made again", () => {
  const made = new WeakMap();
  const lines = (blocks: Block[]) => linesOf(blocks, ALL, w, made);
  const blocks = add([], [note(1, 60, 1, keys), note(2, 62, 1, keys)]);
  const before = lines(blocks);
  const after = lines(add(blocks, [note(4, 64, 1, keys)]));
  expect(after.map(({ gap }) => gap)).toEqual([2, 1, null]);
  expect(after[1]).toBe(before[0]);
  expect(after[2]).toBe(before[1]);
});

test("only the last ones are kept", () => {
  const lines = Array.from({ length: 2000 }, (_, at) => note(at, at % 128, 1, keys));
  const blocks = add([], lines);
  expect(blocks).toHaveLength(500);
  expect(blocks[0]?.at).toBe(1999);
  expect(new Set(blocks.map(({ id }) => id)).size).toBe(500);
});

test("the notes that an output holds are counted", () => {
  const to = { to: "synth" };
  const held = (lines: Noted[]) => heldText(hold({}, lines), ["synth"], w);
  const two = [note(1, 60, 9, to), note(1, 64, 9, to), note(2, 60, 9, to), note(2, 65, 9, { ...to, lost: true })];
  expect(held(two)).toBe("2 notes held on synth: E3 C3.");
  expect(held([...two, note(3, 60, 0, to)])).toBe("1 note held on synth: E3.");
  expect(held([...two, cc(3, 123, 0, { ...to, channel: 2 })])).toContain("2 notes");
  expect(held([...two, cc(3, 123, 0, to)])).toBe("No note is held.");
  // Nobody knows any more.
  expect(held([...two, { type: "missed", value: 3 }])).toBe("No note is held.");
  expect(heldText(hold({}, two), [], w)).toBe("");
});

test("it can be pasted", () => {
  const blocks = add([], [note(1, 60, 9, keys), note(1, 60, 9, { ...synth, by: "arpeggiator" })]);
  const text = textOf(linesOf(blocks, ALL, w), (device) => device, (at) => `${at}s`, w);
  expect(text).toBe(
    "1s  from keys  channel 1  Note on C3  velocity 9\n" +
      "1s    ↳ by Arpeggio to synth  channel 1  Note on C3  velocity 9",
  );
  expect([gapText(0.0124, w), gapText(2.345, w)]).toEqual(["+12\u00a0ms", "+2.35\u00a0s"]);
});
