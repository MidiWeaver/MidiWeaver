import { expect, test } from "vitest";
import { makesNotes } from "../../src/lib/patch";
import { drumOf } from "../../src/lib/synth";
import { Timeline } from "../../src/lib/timeline";

test("notes keep the rhythm of the Pi, whatever the network does", () => {
  const timeline = new Timeline();
  const delays = [0.02, 0.045, 0.021, 0.06, 0.02, 0.05, 0.024, 0.06, 0.035, 0.02];
  const times = delays.map((delay, place) => timeline.place(place * 0.125, 100 + place * 0.125 + delay));
  const steps = times.slice(1).map((time, place) => time - (times[place] ?? 0));
  // Once the slowest is known.
  for (const step of steps.slice(4)) expect(step).toBeCloseTo(0.125, 6);
  times.forEach((time, place) => {
    expect(time).toBeGreaterThanOrEqual(100 + place * 0.125 + (delays[place] ?? 0));
    expect(time).toBeLessThan(100 + place * 0.125 + 0.1);
  });
});

test("both ears hear the same instant, and a note ends after it begins", () => {
  const timeline = new Timeline();
  expect(timeline.place(1, 50)).toBe(timeline.place(1, 50));
  const begun = timeline.place(1.5, 50.9);
  expect(timeline.place(1.51, 50.91)).toBeGreaterThanOrEqual(begun);
});

test("a very late note does not delay the next ones for long", () => {
  const timeline = new Timeline();
  timeline.place(0, 10);
  expect(timeline.place(1, 13)).toBe(13);
  expect(timeline.place(4, 14)).toBeLessThanOrEqual(14.15);
  // The clocks have drifted, and the slow one is forgotten.
  expect(timeline.place(20, 30.2)).toBeCloseTo(30.23);
});

test("each drum has its sound", () => {
  const drums = [36, 38, 39, 42, 46, 49, 45, 75].map(drumOf);
  expect(new Set(drums).size).toBe(drums.length);
});

test("a note is only held for a patch that makes none", () => {
  const patch = (node: "to_cc" | "to_note") => ({
    inputs: { in: "unipolar" as const },
    outputs: { out: "midi" as const },
    flows: [{ from: "in", through: [{ node }], to: "out" }],
  });
  expect(makesNotes(patch("to_note"))).toBe(true);
  expect(makesNotes(patch("to_cc"))).toBe(false);
});
