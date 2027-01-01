import { expect, test } from "vitest";
import type { NodeFile } from "../../src/lib/config";
import {
  type Given,
  STEPS,
  bendOf,
  bent,
  chain,
  fresh,
  isBroken,
  join,
  result,
  retyped,
  split,
} from "../../src/lib/nodes";

const unipolar = (value: number): Given => ({ kind: "unipolar", value, size: 2 });
const bipolar = (value: number): Given => ({ kind: "bipolar", value, size: 2 });
const position = (value: number, size: number): Given => ({ kind: "selector", value, size });
const on = (value: number): Given => ({ kind: "on_off", value, size: 2 });
const last = (nodes: NodeFile[], first: Given) => {
  const to = chain(nodes, first).at(-1)?.to;
  return to ? [to.kind, Number(to.value.toFixed(3))] : null;
};

// The examples of docs/nodes.
test.each<[NodeFile, Given, string, number]>([
  [{ node: "invert" }, unipolar(0.2), "unipolar", 0.8],
  [{ node: "invert" }, bipolar(0.2), "bipolar", -0.2],
  [{ node: "invert" }, on(1), "on_off", 0],
  [{ node: "invert" }, position(0, 4), "selector", 3],
  [{ node: "range", out: [0.2, 0.8] }, unipolar(0.5), "unipolar", 0.5],
  [{ node: "range", out: [1, 0] }, unipolar(0.25), "unipolar", 0.75],
  [{ node: "range", out: [-0.2, 1] }, bipolar(-1), "bipolar", -0.2],
  [{ node: "range", out: [-0.2, 1] }, bipolar(0.5), "bipolar", 0.5],
  [{ node: "range", out: [0.2, 1] }, on(1), "unipolar", 1],
  [bent(0, 0.2), unipolar(0.25), "unipolar", 0.1],
  [bent(-1, 0.2), bipolar(-0.5), "bipolar", -0.2],
  [{ node: "curve", in: [-1, 0, 1], out: [0, 0.2, 1], as: "unipolar" }, bipolar(0), "unipolar", 0.2],
  [{ node: "curve", in: [0, 1], out: [0, 1] }, unipolar(2), "unipolar", 1],
  [{ node: "abs" }, bipolar(-0.5), "unipolar", 0.5],
  [{ node: "zones", at: [0.4], out: [false, true] }, unipolar(0.4), "on_off", 1],
  [{ node: "zones", at: [0.1, 0.7], out: [0, 1, 2] }, unipolar(0.5), "selector", 1],
  [{ node: "zones", at: [0.5], out: [0.3, 1], as: "unipolar" }, unipolar(0), "unipolar", 0.3],
  [{ node: "to_on_off" }, unipolar(0.5), "on_off", 1],
  [{ node: "to_on_off", threshold: 0.9 }, unipolar(0.8), "on_off", 0],
  [{ node: "to_selector", positions: 4 }, unipolar(0.5), "selector", 2],
  [{ node: "to_selector", positions: 4 }, bipolar(1), "selector", 3],
  [{ node: "steps", count: 5 }, unipolar(0.25), "unipolar", 0.25],
  [{ node: "steps", count: 3 }, bipolar(-0.1), "bipolar", 0],
  [{ node: "map", in: [0, 1, 2], out: [2, 0, 1] }, position(0, 3), "selector", 2],
  [{ node: "map", in: [false, true], out: [0, 3] }, on(1), "selector", 3],
  [{ node: "sum", with: 0.6 }, unipolar(0.5), "unipolar", 1.1],
  [{ node: "diff", with: [0.2, 0.1] }, unipolar(0.5), "unipolar", 0.2],
  [{ node: "avg", with: [0.5, 0] }, unipolar(1), "unipolar", 0.5],
  [{ node: "mul", with: 0.5 }, bipolar(-1), "bipolar", -0.5],
  [{ node: "min", with: 0.5 }, unipolar(1), "unipolar", 0.5],
  [{ node: "max", with: 0.5 }, unipolar(0), "unipolar", 0.5],
])("%j makes %j a %s, %f", (node, from, kind, value) => {
  expect(last([node], from)).toEqual([kind, value]);
});

test("a step receives what the one before gives", () => {
  const nodes: NodeFile[] = [
    { node: "invert" },
    { node: "zones", at: [0.4], out: [false, true] },
    { node: "map", in: [false, true], out: [0, 3] },
    { node: "invert" },
  ];
  expect(last(nodes, unipolar(0.1))).toEqual(["selector", 0]);
  expect(last(nodes, unipolar(0.9))).toEqual(["selector", 3]);
  expect(result(nodes, "unipolar")).toBe("selector");
  expect([isBroken(nodes, "unipolar"), isBroken(nodes, "on_off")]).toEqual([false, true]);
  // A position without a result says nothing, and the next steps stay silent.
  const some: NodeFile[] = [{ node: "map", in: [1], out: [true] }, { node: "invert" }];
  expect(last(some, position(0, 2))).toBe(null);
  expect(last(some, position(1, 2))).toEqual(["on_off", 0]);
});

test("a new step suits what it receives", () => {
  const numbers = ["invert", "range", "curve"];
  const divisions = ["to_on_off", "to_selector", "zones", "steps"];
  for (const kind of ["on_off", "unipolar", "bipolar", "selector"] as const) {
    const fitting = STEPS.filter((step) => !isBroken([fresh(step, kind, 4)], kind));
    const expected = {
      on_off: ["invert", "range", "curve", "map", "calc"],
      unipolar: [...numbers, "abs", ...divisions, "calc"],
      bipolar: [...numbers, "abs", ...divisions, "calc"],
      selector: ["invert", "map"],
    };
    expect(fitting).toEqual(expected[kind]);
  }
  expect(fresh("map", "selector", 3)).toEqual({ node: "map", in: [0, 1, 2], out: [0, 1, 2] });
});

test("a step is changed bit by bit", () => {
  expect([bendOf(bent(0, 0.8)), bendOf(bent(-1, 0.2))]).toEqual([0.8, 0.2]);
  expect(bendOf({ node: "curve", in: [0, 0.1, 1], out: [0, 0, 1] })).toBe(null);
  const zones = fresh("zones", "unipolar", 2);
  const three = split(zones);
  expect(three).toEqual({ node: "zones", at: [0.5, 0.75], out: [false, true, false] });
  expect(join(three)).toEqual(zones);
  expect(retyped(three, "selector").out).toEqual([0, 1, 2]);
  expect(split(retyped(zones, "selector")).out).toEqual([0, 1, 2]);
  const values = retyped(three, "unipolar");
  expect([values.out, values.as]).toEqual([[0, 0.5, 1], "unipolar"]);
  expect(retyped(values, "on_off")).toEqual(three);
});
