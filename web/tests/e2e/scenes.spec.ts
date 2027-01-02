/** The scenes, and the page of the settings. */
import { type Page, expect, test } from "@playwright/test";
import { Studio } from "./studio";

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const setupOf = (studio: Studio) => studio.drafts.at(-1)?.files["setup.toml"];
const panel = (page: Page, scene: string) =>
  page.getByRole("region", { name: `Settings of ${scene}` });

test("a scene is made, started and named", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await button(page, "New scene").click();
  await page.getByLabel("Name of the scene").fill("verse");
  await expect(page.getByRole("alert")).toHaveText("This name is already taken.");
  await page.getByLabel("Name of the scene").fill("bridge");
  await button(page, "Create").click();
  const bridge = panel(page, "bridge");
  await expect(bridge).toContainText("Still empty");
  await expect(page.getByRole("status")).toHaveText("1 thing to complete");
  // The engine does not know it yet.
  await expect(button(page, "Switch to bridge")).toHaveCount(0);

  await bridge.getByRole("button", { name: "Add here Program" }).click();
  await expect(bridge).not.toContainText("Still empty");
  await bridge.getByLabel("What starts it").last().selectOption("hold");
  await expect
    .poll(() => setupOf(studio)?.controls?.scene)
    .toEqual({ verse: "button_1", chorus: "button_2", bridge: "hold" });
  await bridge.getByLabel("Name of the scene").fill("solo");
  await bridge.getByLabel("Name of the scene").press("Enter");
  await expect(panel(page, "solo")).toBeVisible();
  await button(page, "Make it the first one").click();
  await expect.poll(() => setupOf(studio)?.start).toBe("solo");
  expect(setupOf(studio)?.scenes?.solo?.send).toHaveLength(1);

  await button(page, "One control for all").click();
  await page.getByLabel("The control").selectOption("chord_knob");
  await button(page, "Add a position").click();
  await button(page, "Take out Position 0").click();
  await expect
    .poll(() => setupOf(studio)?.controls?.scene)
    .toEqual({ from: "chord_knob", scenes: ["chorus", "solo", "solo"] });
  await button(page, "Delete the scene").click();
  await expect.poll(() => Object.keys(setupOf(studio)?.scenes ?? {})).toEqual(["verse", "chorus"]);
  expect(setupOf(studio)?.start).toBe("verse");
});

test("a scene prepares the devices", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await button(page, "Settings of verse").click();
  await button(page, "Edit synth").click();
  await page.getByLabel("Program").fill("");
  await page.getByLabel("Program").press("Enter");
  const verse = () => setupOf(studio)?.scenes?.verse?.send;
  await expect.poll(verse).toEqual([{ to: "synth", channel: 1 }]);
  const cc = async (number: string) => {
    await page.getByLabel("CC number").fill(number);
    await page.getByLabel("CC number").press("Enter");
  };
  await cc("123");
  await expect(page.getByText("CC 123 is a command, not a setting.")).toBeVisible();
  await cc("0");
  await expect(page.getByText("Use the bank instead, above.")).toBeVisible();
  for (const number of ["10", "64", "91"]) await cc(number);
  await page.getByRole("slider", { name: "CC 91" }).fill("0.3");
  await button(page, "Add a bank").click();
  await page.getByLabel("Bank MSB").fill("63");
  await page.getByLabel("Bank MSB").press("Enter");
  await page.getByRole("checkbox", { name: "drums" }).check();
  await expect
    .poll(verse)
    .toEqual([
      { to: ["synth", "drums"], channel: 1, bank: [63, 0], cc: { 10: 0, 64: true, 91: 0.3 } },
    ]);
  await button(page, "Done").click();
  await expect(panel(page, "verse")).toContainText("Reverb CC 91 = 30%");
});

test("the settings hold for the whole setup", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([], "#settings");
  const setup = () => setupOf(studio);
  const tempo = page.getByRole("region", { name: "Tempo" });
  await expect(tempo).toContainText("100 bpm");
  await tempo.getByRole("spinbutton", { name: "Tempo" }).fill("12");
  await tempo.getByRole("spinbutton", { name: "Tempo" }).press("Enter");
  await expect(tempo.getByRole("spinbutton", { name: "Tempo" })).toHaveValue("100");
  for (let tap = 0; tap < 4; tap++) await tempo.getByRole("button", { name: "Tap the tempo" }).click();
  await expect.poll(() => setup()?.clock?.tempo).not.toBe("100bpm");
  await tempo.getByRole("checkbox", { name: /^synth/ }).check();
  await tempo.getByLabel("Start and stop them").selectOption("hold");
  await expect.poll(setup).toMatchObject({ clock: { to: ["synth", "drums"], play: "hold" } });

  await tempo.getByRole("button", { name: "A knob" }).click();
  await expect(page.getByRole("status")).toHaveText("1 thing to complete");
  await tempo.getByLabel("The knob").selectOption("volume");
  await tempo.getByLabel("Fully right").fill("140");
  await tempo.getByLabel("Fully right").press("Enter");
  await expect
    .poll(() => setup()?.clock?.tempo)
    .toMatchObject({ from: "volume", out: ["60bpm", "140bpm"] });
  await tempo.getByRole("button", { name: "A device" }).click();
  await tempo.getByLabel("The device").selectOption("keyboard");
  await expect(tempo).toContainText("keyboard also starts and stops");
  await expect.poll(() => setup()?.clock?.from).toBe("keyboard");
  expect(setup()?.clock?.play).toBeUndefined();

  const boot = page.getByRole("region", { name: "At startup" });
  await boot.getByRole("radio", { name: "chorus" }).check();
  await boot.getByRole("checkbox").check();
  await expect.poll(setup).toMatchObject({ start: "chorus", resume: true });
  const panic = page.getByRole("region", { name: "Panic" });
  await panic.getByRole("button", { name: "Panic now" }).click();
  await expect.poll(() => studio.last("panic")).toBeDefined();
  // Only the wired switches.
  await expect(panic.getByRole("option")).toHaveText(["No button", "hold"]);
  await panic.getByLabel("With a button").selectOption("hold");
  await expect.poll(() => studio.drafts.at(-1)?.files["hardware.toml"]?.panic).toBe("hold");
  const live = page.getByRole("region", { name: "Live" });
  await expect(live.getByRole("option")).toHaveText(["No switch", "hold"]);
  await live.getByLabel("With a switch").selectOption("hold");
  await expect.poll(() => studio.drafts.at(-1)?.files["hardware.toml"]?.live).toBe("hold");
});
