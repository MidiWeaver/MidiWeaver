import { type Page, expect, test } from "@playwright/test";
import demo from "../demo.json" with { type: "json" };
import { PORTS, Studio } from "./studio";

const row = (page: Page, name: string) => page.locator(".row", { hasText: name });
const choose = (page: Page, name: string) => row(page, name).getByRole("button").first().click();
const panel = (page: Page) => page.getByRole("complementary");
const inputs = (page: Page) => page.getByRole("region", { name: "Inputs" });
const inputsOf = (studio: Studio) => studio.drafts.at(-1)?.files["hardware.toml"]?.inputs;

test("the page shows what is plugged in", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await page.getByRole("link", { name: "Devices" }).click();
  const keyboard = page.getByRole("button", { name: /^keyboard/ });
  await expect(keyboard).toHaveText(/KeyStep\s*plugged in/);
  await expect(page.getByRole("button", { name: /^synth/ })).toHaveText(/^\s*synth\s*DIN\s*$/);
  await expect(page.getByRole("region", { name: "Plugged in" })).toContainText("Launchpad Mini");

  // The server is told what to look for.
  await expect.poll(() => studio.last("devices")?.inputs).toEqual({
    controller: { type: "midi", device: "nanoKONTROL" },
    keyboard: { type: "midi", device: "KeyStep" },
  });
  const away = { ...PORTS.inputs, keyboard: { state: "away", ports: [] } };
  studio.tell({ ports: { ...PORTS, inputs: away, fresh: [] } });
  await expect(keyboard).toHaveText(/unplugged/);
  await expect(page.getByRole("link", { name: "Devices , 1 unplugged" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Plugged in" })).toHaveCount(0);

  studio.live({ values: { chord_knob: 1 } });
  await expect(row(page, "chord_knob")).toContainText("minor (1)");
  // Without an engine, nothing can tell.
  studio.tell({ ports: null });
  await expect(page.getByText("The engine does not say what is plugged in.")).toBeVisible();
  studio.tell({ engine: { runs: false, problem: null } });
  await expect(page.getByText("The engine has to run to see what is plugged in.")).toBeVisible();
  await expect(keyboard).toHaveText(/^\s*keyboard\s*KeyStep\s*$/);
  await inputs(page).getByRole("button", { name: "Add a knob or a button" }).first().click();
  await expect(page.getByText("The engine has to run to hear it.")).toBeVisible();
  // The other page is one click away, with Back too.
  await page.goBack();
  await expect(page.getByRole("button", { name: /^moving-filter/ })).toBeVisible();
});

test("the name of a device is not cut short by its state", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 860 });
  await new Studio(page).open([], "#devices");
  const drums = page.getByRole("button", { name: /^drums/ });
  await expect(drums).toHaveText(/plugged in/);
  const port = drums.getByText("BeatStep");
  expect(await port.evaluate((it) => it.scrollWidth <= it.clientWidth)).toBe(true);
});

test("the name of a control keeps its room beside the panel", async ({ page }) => {
  await new Studio(page).open([], "#devices");
  const name = page.getByRole("button", { name: /^filter_knob — / }).locator("b");
  for (const width of [390, 700, 1080, 1180, 1280, 1500]) {
    await page.setViewportSize({ width, height: 860 });
    // One line.
    expect((await name.boundingBox())?.height, `${width}`).toBeLessThan(30);
  }
});

test("a knob is learned when it moves", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await inputs(page).getByRole("button", { name: "Add a knob or a button" }).first().click();
  await expect(page.getByText("Move it now")).toBeVisible();
  await expect.poll(() => studio.asked).toContainEqual({ call: "listen", controls: true, pins: false });

  // That of another device changes nothing, and a known one is recognised.
  studio.hear("KeyStep", 20, 5);
  studio.hear("nanoKONTROL", 16, 5);
  await expect(page.getByText("This is filter_knob, which already has a name.")).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await inputs(page).getByRole("button", { name: "Add a knob or a button" }).first().click();
  studio.hear("nanoKONTROL", 20, 64);
  await expect(panel(page).getByRole("heading", { name: "knob" })).toBeVisible();
  await expect.poll(() => inputsOf(studio)?.knob).toEqual({
    type: "cc",
    source: "controller",
    channel: 1,
    cc: 20,
    exclusive: true,
  });

  studio.hear("nanoKONTROL", 20, 127);
  await expect(panel(page)).toContainText("CC 20 = 127");
  await expect(panel(page).getByRole("button", { name: /^Knob or pedal/ })).toContainText("100%");
  await expect(panel(page).getByRole("button", { name: /^Switch on/ })).toContainText("on");

  // It is in fact an encoder.
  await page.getByRole("checkbox", { name: /^Endless encoder/ }).check();
  studio.hear("nanoKONTROL", 20, 1, [65, 127]);
  await expect(page.getByText("To the right, it sends 1.")).toBeVisible();
  studio.hear("nanoKONTROL", 20, 127);
  await expect(page.getByText("1 to the right, 127 to the left")).toBeVisible();
  studio.hear("nanoKONTROL", 20, 3);
  await expect(page.getByText("Counted: 0 to the left, 3 to the right")).toBeVisible();
  await expect.poll(() => inputsOf(studio)?.knob).toMatchObject({ right: 1, left: 127 });
});

test("a new name follows everywhere, and is undone", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await choose(page, "filter_knob");
  const name = panel(page).getByLabel("Name");
  await name.fill("volume");
  await expect(page.getByText("This name is already taken.")).toBeVisible();
  await name.fill("cut off");
  await name.press("Enter");
  await expect(panel(page).getByRole("heading", { name: "cut_off" })).toBeVisible();
  await expect.poll(() => studio.drafts.length).toBe(1);
  const [draft] = studio.drafts;
  expect(JSON.stringify(draft?.files)).not.toContain("filter_knob");
  expect(draft?.from["hardware.toml"]).toEqual(demo.files["hardware.toml"]);
  await expect(page.getByRole("button", { name: "Apply" })).toBeEnabled();
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(row(page, "filter_knob")).toBeVisible();
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
});

test("another reading can keep the links", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await choose(page, "filter_knob");
  await panel(page).getByRole("button", { name: /^Choice a position/ }).click();
  await expect(page.getByText("1 link no longer fits").first()).toBeVisible();
  await expect(panel(page)).toContainText("cutoff (verse), needs 0 to 100%");
  await panel(page).getByRole("button", { name: /^Keep both readings/ }).click();
  await expect(row(page, "filter_knob_2")).toBeVisible();
  await expect(page.getByText("1 link no longer fits")).toHaveCount(0);
  await expect
    .poll(() => inputsOf(studio))
    .toMatchObject({ filter_knob: { cc: 16 }, filter_knob_2: { cc: 16, as: "selector" } });
});

test("a pedal becomes a switch at a threshold", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await choose(page, "pedal");
  await page.getByRole("button", { name: "Add a step" }).click();
  await page.getByRole("button", { name: /^Zones/ }).click();
  await panel(page).getByRole("spinbutton", { name: "from 50%" }).fill("40");
  await panel(page).getByRole("spinbutton", { name: "from 50%" }).press("Enter");
  studio.hear("KeyStep", 11, 60);
  await expect(panel(page)).toContainText(/Once transformed\s*on/);
  await page.getByRole("checkbox", { name: /^Every other press/ }).check();
  const pedal = { through: [{ node: "zones", at: [0.4], out: [false, true] }], toggle: true };
  await expect.poll(() => inputsOf(studio)?.pedal).toMatchObject(pedal);
  // Without the threshold, it is no longer a switch.
  await page.getByRole("button", { name: "Remove, Zones" }).click();
  await expect(page.getByRole("checkbox", { name: /^Every other press/ })).toHaveCount(0);
  // All is as it was: nothing is left to apply.
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
  await expect(page.getByText("Draft", { exact: true })).toHaveCount(0);
});

test("a device is added, then deleted", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await page.getByRole("button", { name: "Add Launchpad Mini" }).click();
  await panel(page).getByRole("button", { name: "Controller" }).click();
  await panel(page).getByRole("button", { name: "Add", exact: true }).click();
  const device = { type: "midi", device: "Launchpad Mini", icon: "controller" };
  await expect.poll(() => inputsOf(studio)?.launchpad).toEqual(device);
  await expect(page.getByRole("button", { name: /^launchpad/ })).toHaveCount(2);
  await expect
    .poll(() => studio.last("devices"))
    .toMatchObject({ inputs: { launchpad: { type: "midi", device: "Launchpad Mini" } } });
  expect(studio.drafts.at(-1)?.files["hardware.toml"]?.outputs?.launchpad).toEqual(device);

  await page.getByRole("button", { name: /^drums/ }).click();
  await expect(panel(page)).toContainText("These routes cannot do without it and go too");
  await panel(page).getByRole("button", { name: "Delete" }).click();
  await expect(page.getByRole("button", { name: /^drums/ })).toHaveCount(0);
  await expect.poll(() => studio.drafts.at(-1)?.files["setup.toml"]).toBeDefined();
  expect(JSON.stringify(studio.drafts.at(-1)?.files["setup.toml"])).not.toContain("drums");
});

test("a wired switch is found by pressing it", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await page.getByRole("button", { name: "Add something wired" }).click();
  await expect(page.getByRole("button", { name: /^MIDI OUT socket/ })).toBeDisabled();
  await page.getByRole("button", { name: /^Button or switch/ }).click();
  // Without an engine, a pin can still be chosen.
  studio.tell({ engine: { runs: false, problem: null } });
  await expect(panel(page)).toContainText("The engine has to run to find it.");
  await expect(panel(page)).toContainText("Or choose a free pin");
  studio.tell({ engine: { runs: true, problem: null, scenes: [], devices: {} } });
  await page.getByRole("button", { name: "Find its pin" }).click();
  await expect.poll(() => studio.asked).toContainEqual({ call: "listen", controls: true, pins: true });
  studio.tell({ heard: [{ type: "pin", pin: 22 }] });
  await expect(panel(page)).toContainText("GPIO22 pin 15 of the Pi");
  await expect(panel(page)).toContainText("GND pin 14 of the Pi");
  await panel(page).getByRole("button", { name: "Add", exact: true }).click();
  await expect.poll(() => inputsOf(studio)?.button).toEqual({ type: "switch", pin: "GPIO22" });
  await expect(row(page, "GPIO22")).toBeVisible();
});

test("a locked box keeps its wiring", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await page.getByRole("button", { name: "Raspberry Pi", exact: true }).click();
  await page.getByRole("button", { name: "Lock the box" }).click();
  await expect(page.getByRole("button", { name: /^Built-in/ })).toContainText("locked");
  await expect(page.getByRole("button", { name: "Add something wired" })).toHaveCount(0);
  await choose(page, "hold");
  await expect(panel(page)).toContainText("It is built-in, and the box is locked.");
  await expect(panel(page).getByRole("textbox")).toHaveCount(0);
  await expect(panel(page).getByRole("button", { name: "Delete" })).toHaveCount(0);
  await panel(page).getByRole("button", { name: "See the box" }).click();
  await page.getByRole("button", { name: "Unlock the box" }).click();
  await expect(page.getByRole("button", { name: "Add something wired" })).toBeVisible();
});

test("what is wrong prevents applying", async ({ page }) => {
  const studio = new Studio(page);
  const reason = "`cc` must be from 0 to 127";
  const errors = [{ file: "hardware.toml", line: 12, reason }];
  studio.answer = { outdated: [], config: { errors }, texts: {} };
  await studio.open([], "#devices");
  await row(page, "pedal").getByRole("button").last().click();
  await expect(page.getByText(reason)).toBeVisible();
  await expect(page.getByRole("status")).toHaveText("1 error");
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();

  // Someone else has changed the same file: nothing is written over it.
  const config = structuredClone(demo);
  config.files["hardware.toml"].inputs.pedal.cc = 4;
  studio.tell({ config });
  await expect(page.getByRole("alert")).toContainText("Nothing was overwritten");
  await page.getByRole("button", { name: "Drop the draft" }).click();
  await expect(row(page, "pedal")).toContainText("CC 4");
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("on a phone, the panel takes the place of the list", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const studio = new Studio(page);
  await studio.open([], "#devices");
  await choose(page, "filter_knob");
  await expect(row(page, "chord_knob")).toHaveCount(0);
  await page.getByRole("button", { name: /^Choice a position/ }).click();
  const bar = page.getByRole("contentinfo");
  await expect(bar).toContainText("1 link no longer fits");
  await page.getByRole("button", { name: "Remove these links" }).click();
  await expect(bar.getByRole("button", { name: "Apply" })).toBeEnabled();
  await page.getByRole("button", { name: "All the devices" }).click();
  await expect(row(page, "chord_knob")).toBeVisible();
  const wide = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(wide).toBe(390);
});
