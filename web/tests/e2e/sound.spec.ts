/** What is heard, measured: the browser calculates the sound without playing it. */
import { type Page, expect, test } from "@playwright/test";
import { build } from "vite";
import type { Sound } from "../../src/lib/synth";
import { Studio } from "./studio";

let code = "";
test.beforeAll(async () => {
  const built = await build({
    configFile: false,
    logLevel: "error",
    build: { write: false, lib: { entry: "src/lib/synth.ts", formats: ["iife"], name: "made" } },
  });
  const all = [built].flat().flatMap((each) => ("output" in each ? each.output : []));
  code = all.map((chunk) => ("code" in chunk ? chunk.code : "")).join("\n");
});

type Event = [at: number, ...bytes: number[]];
interface Measured {
  /** The level in each ear, for each tenth of a second. */
  left: number[];
  right: number[];
  /** How often the sound crosses zero, in the same way: more if it is bright. */
  crossings: number[];
}

/** One second. `next` is chosen after `events`, for a note that is still held. */
function measure(
  page: Page,
  events: Event[],
  isHeld = false,
  sound: Sound = "plain",
  next?: Sound,
): Promise<Measured> {
  return page.evaluate(
    async ([events, isHeld, instrument, next]) => {
      const { Synth } = (window as unknown as { made: typeof import("../../src/lib/synth") }).made;
      const context = new OfflineAudioContext(2, 48000, 48000);
      const synth = new Synth(context, context.destination, instrument);
      if (isHeld) synth.hold(0);
      for (const [at, ...bytes] of events) synth.play(bytes, at);
      if (next) synth.choose(next, 0.5);
      const sound = await context.startRendering();
      const parts = (data: Float32Array) => Array.from({ length: 10 }, (_, part) => data.slice(part * 4800, (part + 1) * 4800));
      const level = (data: Float32Array) => Math.sqrt(data.reduce((sum, each) => sum + each * each, 0) / data.length);
      const crossings = (data: Float32Array) =>
        data.reduce((sum, each, place) => sum + (each >= 0 !== (data[place - 1] ?? each) >= 0 ? 1 : 0), 0);
      const [left, right] = [sound.getChannelData(0), sound.getChannelData(1)];
      return {
        left: parts(left).map(level),
        right: parts(right).map(level),
        crossings: parts(left).map(crossings),
      };
    },
    [events, isHeld, sound, next] as const,
  );
}

const at = (values: number[], place: number) => values[place] ?? 0;

test("the synthesizer plays notes, and follows the controls", async ({ page }) => {
  await page.goto("about:blank");
  await page.addScriptTag({ content: code });
  const run = (...events: Event[]) => measure(page, events);

  // Little is left but the note itself, whose pitch can be counted.
  const dull: Event = [0, 0xb0, 74, 20];
  const note = await run(dull, [0, 0x90, 69, 100], [0.5, 0x80, 69, 0]);
  expect(at(note.left, 2)).toBeGreaterThan(0.003);
  expect(at(note.left, 2)).toBeCloseTo(at(note.right, 2), 5);
  expect(at(note.left, 9)).toBeLessThan(0.0001);
  // 440 Hz: up and down 44 times in a tenth of a second.
  expect(Math.abs(at(note.crossings, 3) - 88)).toBeLessThan(6);
  // It does not move by itself: only the patch must be heard.
  const whole = await run([0, 0x90, 69, 100]);
  const levels = whole.left.slice(4);
  expect(Math.min(...levels) / Math.max(...levels)).toBeGreaterThan(0.6);
  const soft = await run(dull, [0, 0x90, 69, 30]);
  expect(at(soft.left, 2)).toBeLessThan(at(note.left, 2) / 2);

  const pedal = await run([0, 0xb0, 64, 127], [0, 0x90, 69, 100], [0.2, 0x80, 69, 0], [0.6, 0xb0, 64, 0]);
  expect(at(pedal.left, 5)).toBeGreaterThan(0.01);
  expect(at(pedal.left, 9)).toBeLessThan(0.0001);

  const pan = await run([0, 0x90, 60, 100], [0.4, 0xb0, 10, 127]);
  expect(at(pan.left, 7)).toBeLessThan(at(pan.right, 7) / 100);
  const quiet = await run([0, 0x90, 60, 100], [0.4, 0xb0, 7, 0]);
  expect(at(quiet.left, 7)).toBeLessThan(0.0001);
  const filter = await run([0, 0x90, 60, 100], [0.4, 0xb0, 74, 0]);
  expect(at(filter.left, 7)).toBeLessThan(at(filter.left, 3) / 3);
  // Two semitones up.
  const bend = await run(dull, [0, 0x90, 69, 100], [0.4, 0xe0, 127, 127]);
  expect(at(bend.crossings, 7) / at(bend.crossings, 3)).toBeCloseTo(2 ** (2 / 12), 1);
  const wheel = await run(dull, [0, 0x90, 69, 100], [0, 0xb0, 1, 127]);
  expect(new Set(wheel.crossings).size).toBeGreaterThan(new Set(note.crossings.slice(0, 5)).size);
  // Another sound: it fades while the key is held.
  const bell = await run([0, 0xc0, 11], [0, 0x90, 69, 100]);
  expect(at(bell.left, 9)).toBeLessThan(at(bell.left, 1) / 3);
  const off = await run([0, 0x90, 60, 100], [0.4, 0xb0, 123, 0]);
  expect(at(off.left, 9)).toBeLessThan(0.0001);
  for (const drum of [36, 38, 39, 42, 46, 49, 45, 75]) {
    expect(at((await run([0, 0x99, drum, 110])).left, 0)).toBeGreaterThan(0.005);
  }

  // The note that is held follows the CCs, on any channel.
  const held = await measure(page, [[0.4, 0xb4, 7, 0]], true);
  expect(at(held.left, 3)).toBeGreaterThan(0.01);
  expect(at(held.left, 9)).toBeLessThan(0.0001);
});

test("an instrument is chosen, unless the patch does it", async ({ page }) => {
  await page.goto("about:blank");
  await page.addScriptTag({ content: code });
  const key: Event = [0, 0x90, 69, 100];
  const run = (sound: Sound, events: Event[], next?: Sound) => measure(page, events, false, sound, next);
  const plain = await run("plain", [key]);
  const bells = await run("bells", [key]);
  expect(at(bells.left, 9)).toBeLessThan(at(plain.left, 9) / 10);
  // The same sound as with its program.
  expect(bells).toEqual(await run("plain", [[0, 0xc0, 11], key]));
  expect(await run("organ", [[0, 0xc0, 11], key])).toEqual(bells);
  expect(await run("drums", [[0, 0xc0, 11], key])).toEqual(bells);
  // What is held is played again, except with a program.
  const again = await run("bells", [key], "plain");
  expect(again.left.slice(0, 5)).toEqual(bells.left.slice(0, 5));
  expect(at(again.left, 9)).toBeGreaterThan(at(plain.left, 9) / 2);
  expect(await run("organ", [[0, 0xc0, 11], key], "plain")).toEqual(bells);
  const released = await run("plain", [key, [0.2, 0x80, 69, 0]], "organ");
  expect(at(released.left, 9)).toBeLessThan(0.0001);

  // The keys of the page have several drums, on any channel.
  const hit = async (note: number, status = 0x90) =>
    (await run("drums", [[0, status, note, 110]])).crossings.slice(0, 1);
  expect(await hit(36)).toEqual(await hit(60));
  const all = await Promise.all([60, 62, 65, 69].map((note) => hit(note)));
  expect(new Set(all.flat()).size).toBe(4);
  // A note that is held goes on with any of them, even one that fades.
  for (const sound of ["bells", "drums"] as const) {
    const held = await measure(page, [], true, sound);
    expect(at(held.left, 9)).toBeGreaterThan(0.01);
    const other = await measure(page, [], true, "plain", sound);
    expect(at(other.left, 9)).toBeGreaterThan(0.01);
  }
});

/** Gives access to the sound that the page makes. */
const spy = () => {
  const all: AnalyserNode[] = [];
  Object.assign(window, { ears: all });
  const connect = AudioNode.prototype.connect as (...to: unknown[]) => AudioNode;
  AudioNode.prototype.connect = function (this: AudioNode, to: unknown, ...rest: number[]) {
    if (to instanceof AudioDestinationNode && this.context instanceof AudioContext) {
      const split = new ChannelSplitterNode(this.context, { numberOfOutputs: 2 });
      connect.call(this, split);
      for (const ear of [0, 1]) {
        const look = new AnalyserNode(this.context, { fftSize: 2048 });
        connect.call(split, look, ear);
        all.push(look);
      }
    }
    return connect.call(this, to, ...rest);
  } as typeof AudioNode.prototype.connect;
};
/** What sounds now, on the left and on the right. */
const heard = (page: Page) =>
  page.evaluate(() =>
    (window as unknown as { ears: AnalyserNode[] }).ears.map((ear) => {
      const data = new Float32Array(ear.fftSize);
      ear.getFloatTimeDomainData(data);
      return Math.max(...data) > 0.003;
    }),
  );

test("a patch is heard: before, after, or one in each ear", async ({ page }) => {
  await page.addInitScript(spy);
  const studio = new Studio(page);
  await studio.open([], "#patches/moving-filter");
  const tried = page.getByRole("region", { name: "Try it here" });
  await expect.poll(() => studio.last("try")).toMatchObject({ sound: false });
  await tried.getByRole("button", { name: "Listen" }).click();
  await expect.poll(() => studio.last("try")).toMatchObject({ sound: true });
  // It has keys.
  await expect(tried.getByRole("checkbox", { name: "Hold a note" })).toHaveCount(0);
  const id = studio.last("try")?.id ?? 0;
  const tell = (played: unknown[], from = id) => studio.tell({ sound: { id: from, played } });

  tell([[0.1, null, [0x90, 60, 100]]], id - 1);
  tell([[0.1, "trial", [0x90, 60, 100]]]);
  await page.waitForTimeout(200);
  expect(await heard(page)).toEqual([false, false]);
  // Only the key, and not what the patch makes of it.
  tell([[0.4, null, [0x90, 60, 100]]]);
  await page.waitForTimeout(200);
  expect(await heard(page)).toEqual([false, false]);
  await tried.getByRole("button", { name: "Before" }).click();
  await expect.poll(() => heard(page)).toEqual([true, true]);
  await tried.getByRole("button", { name: "One in each ear" }).click();
  await expect(tried).toContainText("Before left, after right.");
  await expect.poll(() => heard(page)).toEqual([true, false]);
  tell([[1.5, null, [0x80, 60, 0]], [1.5, "out", [0x90, 64, 100]]]);
  await expect.poll(() => heard(page)).toEqual([false, true]);
  await tried.getByRole("slider", { name: "Volume" }).fill("0");
  await expect.poll(() => heard(page)).toEqual([false, false]);
  await tried.getByRole("slider", { name: "Volume" }).fill("0.5");
  await expect.poll(() => heard(page)).toEqual([false, true]);

  // The instrument changes at once, without trying the patch again.
  const tries = studio.asked.filter(({ call }) => call === "try").length;
  const instrument = tried.getByLabel("Instrument");
  await expect(instrument).toHaveValue("plain");
  await instrument.selectOption("Bass");
  await expect.poll(() => heard(page)).toEqual([false, true]);
  expect(studio.asked.filter(({ call }) => call === "try")).toHaveLength(tries);
  await instrument.selectOption("Drums");
  await expect.poll(() => heard(page)).toEqual([false, false]);
  await instrument.selectOption("Organ");

  // Without the Pi, nothing would release the note.
  studio.close();
  await expect.poll(() => heard(page)).toEqual([false, false]);
  // It is back, and has forgotten the trial.
  await expect.poll(() => studio.last("try")?.id).toBeGreaterThan(id);
  await tried.getByRole("button", { name: "Listen" }).click();
  await expect.poll(() => studio.last("try")).toMatchObject({ sound: false });
  // This browser keeps it.
  await page.reload();
  await tried.getByRole("button", { name: "Listen" }).click();
  await expect(instrument).toHaveValue("organ");
});

test("a note is held to hear a patch that only gives CCs", async ({ page }) => {
  await page.addInitScript(spy);
  const studio = new Studio(page);
  await studio.open([], "#patches");
  await page.getByRole("button", { name: "New patch" }).click();
  await page.getByRole("button", { name: /^Knob or pedal/ }).click();
  await page.getByRole("complementary").getByRole("button", { name: /^CC/ }).click();
  const tried = page.getByRole("region", { name: "Try it here" });
  await tried.getByRole("button", { name: "Listen" }).click();
  const hold = tried.getByRole("checkbox", { name: "Hold a note" });
  await expect(hold).toBeChecked();
  await expect.poll(() => heard(page)).toEqual([true, true]);
  await hold.uncheck();
  await expect.poll(() => heard(page)).toEqual([false, false]);
  await hold.check();
  await expect.poll(() => heard(page)).toEqual([true, true]);
  await page.getByRole("link", { name: "Devices" }).click();
  await expect.poll(() => heard(page)).toEqual([false, false]);
});
