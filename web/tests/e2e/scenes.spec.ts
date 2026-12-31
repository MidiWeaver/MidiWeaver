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
  await page.getByLabel("drums").check();
  await expect
    .poll(verse)
    .toEqual([
      { to: ["synth", "drums"], channel: 1, bank: [63, 0], cc: { 10: 0, 64: true, 91: 0.3 } },
    ]);
  await button(page, "Done").click();
  await expect(panel(page, "verse")).toContainText("Reverb CC 91 = 30%");
});
