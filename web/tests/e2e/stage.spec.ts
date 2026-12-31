import { type Page, expect, test } from "@playwright/test";
import { DEVICES, LOAD, Studio } from "./studio";

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const leave = (page: Page) => button(page, "Hold to leave");
const heading = (page: Page) => page.getByRole("heading", { level: 1 });
const on = { stage: { on: true, switch: null } };
const off = { stage: { on: false, switch: null } };

test("someone goes on stage, and has to hold a button to leave", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([off]);
  await button(page, "New scene").click();
  await page.getByLabel("Name of the scene").fill("bridge");
  await button(page, "Create").click();
  await expect(button(page, "bridge")).toBeVisible();
  await button(page, "Go live").click();
  await expect.poll(() => studio.last("stage")).toEqual({ call: "stage", on: true });
  // Not before the Pi says so.
  await expect(page.locator("#setup")).toBeVisible();
  studio.tell(on);
  await expect(heading(page)).toHaveText("Live");
  await expect(page.getByRole("link")).toHaveCount(0);

  // Only what can be started, and not the draft.
  const scenes = page.getByRole("group", { name: "Scenes" }).getByRole("button");
  await expect(scenes).toHaveText([/verse\s*Playing/, /chorus\s*button_2/]);
  await scenes.nth(1).click();
  await expect.poll(() => studio.last("scene")).toEqual({ call: "scene", name: "chorus" });
  studio.live({ scene: "chorus" });
  await expect(scenes.nth(1)).toHaveAttribute("aria-pressed", "true");
  await button(page, "Panic").click();
  await expect.poll(() => studio.last("panic")).toBeDefined();
  await expect(page.getByText("Everything is released")).toBeVisible();

  const last = () => studio.last("stage")?.on;
  await leave(page).click();
  await expect(page.getByText("Hold it for one second.")).toBeVisible();
  await page.waitForTimeout(1200);
  expect(last()).toBe(true);
  await leave(page).click({ delay: 1200 });
  await expect.poll(last).toBe(false);
  studio.tell(off);
  await expect(heading(page)).toHaveText("The show is over");
  await button(page, "Go live again").click();
  await expect.poll(last).toBe(true);
  studio.tell(on);
  await leave(page).focus();
  await page.keyboard.down("Enter");
  await expect.poll(last).toBe(false);
  await page.keyboard.up("Enter");
  studio.tell(off);
  await button(page, "Back to the page").click();
  await expect(button(page, "bridge")).toBeVisible();
});

test("a switch locks the page until it is off", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([{ stage: { on: true, switch: "hold" } }], "#settings");
  await expect(page.getByText("Locked by hold")).toBeVisible();
  await expect(leave(page)).toHaveCount(0);
  await page.evaluate(() => (location.hash = "#files"));
  await expect(heading(page)).toHaveText("Live");
  studio.tell(off);
  await expect(heading(page)).toHaveText("The show is over");
});

test("what goes wrong on stage is told", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open([on]);
  await expect(heading(page)).toHaveText("Live");
  const alerts = page.getByRole("alert");
  await expect(alerts).toHaveCount(0);
  const engine = { runs: true, problem: null, scenes: ["verse", "chorus"] };
  studio.tell({ engine: { ...engine, devices: { ...DEVICES, "output drums": null } } });
  await expect(alerts).toContainText(["BeatStep (drums) is unplugged"]);
  const synth = { rate: 900, cable: 1, late: 0.4 };
  studio.tell({ load: { ...LOAD, outputs: { ...LOAD.outputs, synth } } });
  await expect(alerts).toContainText(["BeatStep", "The cable of synth is late"]);
  // It stays there without the server, and nobody believes that it answers.
  studio.close();
  await expect(page.getByText("Connection lost")).toBeVisible();
  await expect(heading(page)).toHaveText("Live");
  await expect(button(page, "Panic")).toBeDisabled();
});

test("the stage fits on a phone", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const studio = new Studio(page);
  const scenes = Array.from({ length: 12 }, (_, place) => `${place + 10}_a_rather_long_name`);
  const engine = { runs: true, problem: null, scenes, devices: DEVICES };
  const long = { rate: 900, cable: 1, late: 0.4 };
  await studio.open([on, { engine }, { load: { ...LOAD, outputs: { "a rather long name": long } } }]);
  await expect(button(page, "Panic")).toBeInViewport({ ratio: 1 });
  await expect(leave(page)).toBeInViewport({ ratio: 1 });
  // What is too long is cut, and the alert below has the whole name.
  const end = page.locator(".outputs b");
  await expect(end).toContainText("a rather long name");
  expect(await end.evaluate((text) => text.getBoundingClientRect().right)).toBeLessThanOrEqual(374);
  // It goes as far as the scenes below.
  const right = (button: Element) => button.getBoundingClientRect().right;
  expect(await leave(page).evaluate(right)).toBe(374);
  const size = () =>
    page.evaluate(() => [document.documentElement.scrollWidth, document.documentElement.scrollHeight]);
  expect(await size()).toEqual([390, 844]);
  await button(page, /21_/).click();
  await expect.poll(() => studio.last("scene")?.name).toBe("21_a_rather_long_name");
});
