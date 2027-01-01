import { type Page, expect, test } from "@playwright/test";
import type { PatchFile } from "../../src/lib/config";
import demo from "../demo.json" with { type: "json" };
import { Studio } from "./studio";

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const panel = (page: Page) => page.getByRole("complementary");
const line = (page: Page, place: number) => page.getByRole("region", { name: `Line ${place}` });
const patchOf = (studio: Studio, name: string) => studio.drafts.at(-1)?.files[`patches/${name}.toml`];

test("the page lists the patches, and opens one", async ({ page }) => {
  await new Studio(page).open();
  await page.getByRole("link", { name: "Patches" }).click();
  const card = page.getByRole("link", { name: /^moving-filter/ });
  await expect(card).toContainText("Three movements for one filter");
  await expect(card).toContainText("Used in verse");
  await card.click();
  await expect(page).toHaveURL(/#patches\/moving-filter$/);
  await expect(line(page, 4)).toContainText("Sum");
  await expect(line(page, 4)).toContainText("sweep");
  await expect(panel(page)).toContainText("Used by");
  await page.goBack();
  await expect(card).toBeVisible();
  await page.goto("/#patches/none");
  await expect(page.getByText("There is no such patch.")).toBeVisible();
});

test("a patch opens from the setup", async ({ page }) => {
  await new Studio(page).open();
  await button(page, /^moving-filter/).click();
  await page.getByRole("link", { name: "Edit this patch" }).click();
  await expect(page.getByLabel("Name")).toHaveValue("moving-filter");
});

test("a new patch starts from what it receives", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches");
  await button(page, "New patch").click();
  await button(page, /^Knob or pedal/).click();
  await expect(panel(page).getByRole("heading").first()).toHaveText("What does this value become?");
  await expect(panel(page)).toContainText("out needs MIDI.");
  await expect(page.getByRole("status")).toHaveText("1 line to finish");
  // A knob makes no note.
  await expect(panel(page).getByRole("button", { name: /^Note/ })).toHaveCount(0);
  await panel(page).getByRole("button", { name: /^CC/ }).click();
  await page.getByRole("spinbutton", { name: "CC number" }).fill("71");
  await page.getByRole("spinbutton", { name: "CC number" }).press("Enter");
  await expect.poll(() => patchOf(studio, "patch")).toEqual({
    inputs: { knob: "unipolar" },
    outputs: { out: "midi" },
    flows: [
      { from: "knob", through: [{ node: "to_cc", cc: 71, channel: 1 }], to: "out" },
    ],
  });
  for (let step = 0; step < 3; step++) await button(page, "Undo").click();
  await expect(page.getByText("There is no such patch.")).toBeVisible();
});

test("a slider is undone at once", async ({ page }) => {
  await new Studio(page).open([], "#patches/moving-filter");
  await line(page, 2).getByRole("button", { name: /^Limits/ }).click();
  const slider = page.getByRole("slider", { name: "At the highest" });
  await slider.focus();
  for (let step = 0; step < 5; step++) await slider.press("ArrowRight");
  await expect(slider).toHaveValue("0.45");
  await button(page, "Undo").click();
  await expect(slider).toHaveValue("0.4");
  await expect(button(page, "Undo")).toBeDisabled();
});

test("a knob takes a setting, and gives it back", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches/moving-filter");
  await line(page, 2).getByRole("button", { name: /^Envelope/ }).click();
  await button(page, "Let it be set, Decay").click();
  await button(page, /^A knob, all along its travel/).click();
  // The patch is already used: its route has no such knob.
  const file = () => patchOf(studio, "moving-filter");
  await expect.poll(() => file()?.inputs?.knob).toEqual({ type: "unipolar", optional: true });
  expect(file()?.params).toEqual({ decay: { type: "duration", default: "300ms" } });
  await expect(line(page, 5)).toContainText("60 ms to 1500 ms");
  await panel(page).getByLabel("Name").fill("fall");
  await panel(page).getByLabel("Name").press("Enter");
  await expect.poll(() => file()?.flows?.[4]?.to).toBe("$fall");
  await button(page, "Back to a fixed value").click();
  await expect(line(page, 5)).toHaveCount(0);
  await expect.poll(() => file()?.params).toBeUndefined();
});

test("the choices of a parameter are changed", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches/chord-bass");
  const chord = page.getByRole("region", { name: "What can be set" }).getByRole("button");
  await chord.click();
  await expect(chord).toContainText("3 choices");
  await page.getByLabel("Choice 3, Separated by commas").fill("0 7");
  await page.getByLabel("Choice 3, Separated by commas").press("Enter");
  await button(page, "Remove choice 2").click();
  await expect.poll(() => patchOf(studio, "chord-bass")?.params?.chord).toEqual({
    type: "selector",
    options: [
      [0, 4, 7],
      [0, 7],
    ],
    names: ["major", "seventh"],
    default: 0,
  });
});

test("a line goes to a new signal", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches/chord-bass");
  await line(page, 3).getByRole("button", { name: "Goes to high" }).click();
  await button(page, /^A new signal/).click();
  await page.getByLabel("Name of the line").fill("The filter");
  await page.getByLabel("Name of the line").press("Enter");
  await expect
    .poll(() => patchOf(studio, "chord-bass")?.flows?.[2])
    .toMatchObject({ name: "The filter", from: "knob", to: "signal" });
  expect(patchOf(studio, "chord-bass")?.signals).toEqual({ signal: "midi" });
  await button(page, "Remove the line").click();
  await expect.poll(() => patchOf(studio, "chord-bass")?.signals).toBeUndefined();
});

test("a patch is tried without the engine", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches/moving-filter");
  await expect.poll(() => studio.last("try")?.patch).toEqual(demo.files["patches/moving-filter.toml"]);
  const id = studio.last("try")?.id ?? 0;
  const flows = [[{ midi: { notes: [64], last: [] } }], [], [], [{ unipolar: 0.5 }]];
  const last = [{ type: "cc", channel: 1, number: 74, value: 77 }];
  studio.tell({ trial: { id, flows, outputs: { out: { notes: [64], last } } } });
  const tried = page.getByRole("region", { name: "Try it here" });
  await expect(tried).toContainText("CC 74 = 77");
  await expect(line(page, 1)).toContainText("E3");
  await expect(line(page, 4)).toContainText("50%");
  // That of before says nothing of this one.
  studio.tell({ trial: { id: id - 1, flows, outputs: { out: { notes: [], last: [] } } } });

  await tried.getByRole("button", { name: "Play E3" }).click();
  await expect.poll(() => studio.last("play")).toEqual({ call: "play", input: "keys", note: 64, velocity: 100 });
  await tried.getByRole("slider", { name: "cutoff" }).fill("0.8");
  await expect.poll(() => studio.last("turn")).toEqual({ call: "turn", name: "cutoff", value: 0.8 });
  await expect(tried).toContainText("CC 74 = 77");

  // It goes on with the same key and knob after a change.
  await line(page, 2).getByRole("button", { name: /^Limits/ }).click();
  await button(page, "Remove").last().click();
  await expect.poll(() => studio.last("try")?.id).toBeGreaterThan(id);
  const after = () => studio.asked.slice(studio.asked.findLastIndex(({ call }) => call === "try"));
  await expect.poll(() => after().slice(1)).toEqual([
    { call: "turn", name: "cutoff", value: 0.8 },
    { call: "play", input: "keys", note: 64, velocity: 100 },
  ]);
  await page.getByRole("link", { name: "Devices" }).click();
  await expect.poll(() => studio.last("try")?.patch).toBeNull();
});

test("a trial goes on when the page is seen again", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches/chord-bass");
  await expect.poll(() => studio.last("try")?.id).toBe(1);
  const show = (hidden: boolean) =>
    page.evaluate((hidden) => {
      Object.defineProperty(document, "hidden", { value: hidden, configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
    }, hidden);
  await show(true);
  await show(false);
  await expect.poll(() => studio.last("try")?.id).toBe(2);
});

test("the routes go with their patch", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches/moving-filter");
  await button(page, "Delete the patch").click();
  await expect(page.getByRole("alert")).toHaveText("This route goes with it.");
  await button(page, "Delete the patch").click();
  await expect(page.getByRole("link", { name: /^moving-filter/ })).toHaveCount(0);
  await expect.poll(() => patchOf(studio, "moving-filter")).toBeNull();
  const routes = studio.drafts.at(-1)?.files["setup.toml"]?.scenes?.verse?.routes;
  expect(routes?.map(({ use }) => use)).toEqual(["to_cc"]);
});

test("on a phone, the panel takes the place of the patch", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await new Studio(page).open([], "#patches/chord-bass");
  await line(page, 1).getByRole("button", { name: /^Channel/ }).click();
  await expect(panel(page).getByRole("heading")).toContainText("set_channel");
  await expect(line(page, 1)).toHaveCount(0);
  await button(page, "Back to the patch").click();
  await expect(line(page, 1)).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
});

test("messages give a value", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#patches");
  await button(page, "New patch").click();
  await button(page, /^MIDI messages/).click();
  // The same name as the node that makes a CC, whose triangle is before it.
  const offer = panel(page).getByRole("button", { name: /^CC Takes/ });
  await expect(offer.locator(".name > :last-child")).toHaveJSProperty("tagName", "svg");
  await offer.click();
  await expect(page.getByRole("status")).toHaveText("1 line to finish");
  await page.getByLabel("Only one channel").click();
  await expect.poll(() => patchOf(studio, "patch")?.flows?.[0]?.through?.at(-1)).toEqual({
    node: "from_cc",
    cc: 1,
    channel: 1,
  });
});

/** Each node with its panel: what it shows must not fail. */
test("every node opens", async ({ page }) => {
  const failed: string[] = [];
  page.on("pageerror", ({ message }) => failed.push(message));
  const studio = new Studio(page);
  const config = structuredClone(demo) as unknown as { files: Record<string, PatchFile> };
  const kinds = { m: "midi", u: "unipolar", b: "bipolar", o: "on_off" } as const;
  const inputs = { ...kinds, s: { type: "selector", positions: 3 } } as PatchFile["inputs"];
  const channel = 1;
  const flows: Record<string, PatchFile["flows"]> = {
    m: [
      { through: [{ node: "filter", except_type: ["clock"], cc: [1, 2] }], to: "out" },
      { through: [{ node: "split", first: 40 }, { node: "transpose", semitones: 5 }], to: "out" },
      { through: [{ node: "scale", root: 60, intervals: [0, 1] }], to: "out" },
      { through: [{ node: "velocity", in: [0, 0.5, 1], out: [0, 0.2, 1] }], to: "out" },
      { through: [{ node: "chord", intervals: [0, 5] }, { node: "delay", time: "1/4t" }], to: "out" },
      { through: [{ node: "arpeggiator", step: "8Hz", hits: 3, steps: 8 }], to: "out" },
      { through: [{ node: "lfo", period: "1s", shape: "saw" }, { node: "to_aftertouch", channel }], to: "out" },
      { through: [{ node: "from_velocity" }, { node: "to_on_off", threshold: 0.9 }, { node: "to_cc", cc: 1, channel }], to: "out" },
      { through: [{ node: "from_note" }, { node: "steps", count: 5 }, { node: "to_cc", cc: 1, channel }], to: "out" },
      { through: [{ node: "from_cc", cc: 1, channel }, { node: "smooth", time: "50ms" }, { node: "to_cc", cc: 2, channel }], to: "out" },
      { through: [{ node: "from_pitchbend" }, { node: "to_selector", positions: 5 }, { node: "to_program", channel }], to: "out" },
      { through: [{ node: "from_aftertouch" }, { node: "to_cc", cc: 1, channel }], to: "out" },
    ],
    u: [
      { through: [{ node: "curve", in: [0, 1], out: [1, 0], as: "bipolar" }, { node: "to_pitchbend", channel }], to: "out" },
      { through: [{ node: "zones", at: [0.5], out: [0, 1] }, { node: "to_program", channel, bank: { from: "s", options: [0, 1, 2] } }], to: "out" },
      { through: [{ node: "unheard" }], to: "out" },
    ],
    b: [{ through: [{ node: "abs" }, { node: "avg", with: ["u", 0.5] }, { node: "to_cc", cc: 1, channel }], to: "out" }],
    o: [
      { through: [{ node: "invert" }, { node: "to_note", note: 60, channel }], to: "out" },
      { through: [{ node: "to_selector", positions: 3, mode: "next" }, { node: "to_program", channel }], to: "out" },
    ],
    s: [{ through: [{ node: "map", in: [0, 1, 2], out: [2, 1, 0] }, { node: "to_program", channel, bank: 300 }], to: "out" }],
  };
  const all = Object.entries(flows).flatMap(([from, some]) => (some ?? []).map((flow) => ({ from, ...flow })));
  config.files["patches/all.toml"] = { inputs, outputs: { out: "midi" }, flows: all };
  await studio.open([{ config }], "#patches/all");
  let count = 0;
  for (const [place, { through = [] }] of all.entries()) {
    for (const { node } of through) {
      await line(page, place + 1).getByRole("button", { name: node }).click();
      await expect(panel(page).getByRole("heading").first()).toContainText(node);
      const help = panel(page).getByRole("link", { name: `Help: ${node}`, exact: true });
      const about = node === "unheard" ? "index" : node;
      await expect(help).toHaveAttribute("href", new RegExp(`/nodes/${about}\\.html$`));
      count++;
    }
  }
  expect(count).toBe(38);
  expect(failed).toEqual([]);
});
