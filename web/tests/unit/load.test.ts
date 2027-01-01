import { expect, test } from "vitest";
import { busy, processor, worst } from "../../src/lib/load";
import { load } from "../../src/lib/words";

const w = await load("en");
const french = await load("fr");
const free = { rate: 12, cable: null, late: null };
const din = { rate: 40, cable: 0.31, late: 0.001 };
const late = { rate: 900, cable: 1.02, late: 0.42 };

test("an output is on time, late, or only counted", () => {
  expect(busy("a", free, w)).toEqual({ name: "a", late: false, text: "12 messages/s", share: null });
  expect(busy("a", din, w)).toEqual({ name: "a", late: false, text: "on time", share: 31 });
  expect(busy("a", late, french)).toMatchObject({ late: true, text: "0,4\u00a0s de retard", share: 100 });
});

test("the header shows the output to look at first", () => {
  const first = (outputs: object) => worst({ cpu: null, outputs } as never, w)?.name;
  expect(first({ free, din, late })).toBe("late");
  expect(first({ free, din })).toBe("din");
  expect(first({ free, other: { ...free, rate: 30 } })).toBe("other");
  expect(first({})).toBeUndefined();
  expect(worst({ cpu: null, outputs: null }, w)).toBeNull();
});

test("the processor is shared out", () => {
  const cpu = { engine: 2.1, web: 0.4, system: 9, cores: 4 };
  const shown = processor({ cpu, outputs: null }, w);
  expect(shown?.total).toBe("12%");
  expect(shown?.parts.map(({ name, text, more }) => name + more + " " + text)).toEqual([
    "Engine, 8.4% of one core 2.1%",
    "Interface 0.4%",
    "System 9.0%",
  ]);
  expect(processor({ cpu: { ...cpu, engine: null }, outputs: null }, w)?.parts.length).toBe(2);
});
