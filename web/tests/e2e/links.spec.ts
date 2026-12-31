/** What someone changes in the page of the setup. */
import { type Page, expect, test } from "@playwright/test";
import type { RouteFile } from "../../src/lib/config";
import { Studio } from "./studio";

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const plug = (page: Page, id: string) => page.locator(`[data-plug="${id}"] .grab`);
const target = (page: Page, id: string) => page.locator(`[data-target="${id}"]`);
const route = (page: Page, name: string) => page.locator(".route", { hasText: name });
const setupOf = (studio: Studio) => studio.drafts.at(-1)?.files["setup.toml"];
const verse = (studio: Studio): RouteFile[] | undefined => setupOf(studio)?.scenes?.verse?.routes;
const status = (page: Page, text: string) =>
  expect(page.getByRole("status").filter({ hasText: text })).toBeVisible();

async function drag(page: Page, from: string, to: string) {
  await plug(page, from).hover();
  await page.mouse.down();
  await expect(target(page, to)).toBeVisible();
  const box = await target(page, to).boundingBox();
  if (!box) throw new Error(`no ${to}`);
  await page.mouse.move(box.x + 60, box.y + 12, { steps: 4 });
  await expect(page.locator(".loose")).toHaveCount(1);
  await page.mouse.up();
}

test("a link is drawn from a control", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await drag(page, "s:volume", "p:2|in");
  await expect.poll(() => verse(studio)?.[1]?.from).toEqual(["pedal", "volume"]);
  // Drawn at once, and the route is open.
  await expect(route(page, "to_cc")).toContainText("← pedal and volume");
  await button(page, "Remove the link with pedal").click();
  await expect.poll(() => verse(studio)?.[1]?.from).toBe("volume");
  await button(page, "Undo").click();
  await button(page, "Undo").click();
  // Nothing is left to apply.
  await expect(button(page, "Undo")).toHaveCount(0);
});

test("only what fits is offered, with what it does", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await button(page, /^volume/).click();
  await button(page, "Link volume").click();
  await expect(target(page, "p:1|cutoff")).toContainText("replaces filter_knob");
  await expect(target(page, "p:2|in")).toContainText("with pedal");
  // A parameter that nothing moved.
  await expect(target(page, "p:0|velocity")).toContainText("link here");
  await expect(target(page, "p:1|keys")).toHaveCount(0);
  await target(page, "p:1|cutoff").click();
  await expect.poll(() => verse(studio)?.[0]?.inputs?.cutoff).toBe("volume");

  // A device goes straight to another one, in every scene.
  await page.getByRole("button", { name: "Every scene", exact: true }).click();
  await plug(page, "s:keyboard").click();
  await expect(page.getByRole("status").filter({ hasText: "Choose where keyboard goes" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(target(page, "x:drums")).toHaveCount(0);
  await plug(page, "s:keyboard").click();
  await target(page, "x:drums").getByRole("button").first().click();
  await expect
    .poll(() => setupOf(studio)?.routes?.at(-1))
    .toEqual({ from: "keyboard", to: "drums" });
});

test("a link is removed by a click on its cable", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  const middle = await page.locator('[data-cable="s:pedal p:2|in"]').evaluate((path) => {
    const cable = path as unknown as SVGPathElement;
    const { x, y } = cable.getPointAtLength(cable.getTotalLength() / 2);
    const box = cable.ownerSVGElement?.getBoundingClientRect();
    return { x: x + (box?.x ?? 0), y: y + (box?.y ?? 0) };
  });
  await page.mouse.click(middle.x, middle.y);
  await expect(page.getByText("pedal → CC in")).toBeVisible();
  await button(page, "Remove the link").click();
  await expect.poll(() => verse(studio)?.[1]?.from).toBeUndefined();
  await status(page, "1 thing to complete");
  await expect(route(page, "to_cc")).toContainText("to link");
});

test("a patch goes between a control and a device", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await plug(page, "s:pedal").click();
  await target(page, "x:synth").getByRole("button").first().click();
  const chooser = page.getByRole("region", { name: "Which patch?" });
  await expect(chooser).toContainText("synth needs MIDI");
  await chooser.getByRole("button", { name: /^CC/ }).click();
  await expect
    .poll(() => verse(studio)?.[2])
    .toEqual({ from: "pedal", use: "to_cc", params: { cc: 11, channel: 1 }, to: "synth" });
  // The new route is open: its settings are there.
  await page.getByRole("spinbutton", { name: "CC number" }).fill("1");
  await page.getByRole("spinbutton", { name: "CC number" }).press("Enter");
  await expect.poll(() => verse(studio)?.[2]?.params?.cc).toBe(1);
  await button(page, "Remove this route").click();
  await expect(page.locator(".route")).toHaveCount(3);

  await button(page, "Add a patch").click();
  await chooser.getByRole("button", { name: /^moving-filter/ }).click();
  await status(page, "3 things to complete");
  await expect(button(page, "Apply")).toBeDisabled();
});

test("a new patch opens, already linked", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await plug(page, "s:volume").click();
  await target(page, "new").click();
  await button(page, /^Create a patch/).click();
  await expect(page).toHaveURL(/#patches\/patch$/);
  await expect.poll(() => verse(studio)?.[2]).toEqual({ from: "volume", use: "patch" });
  expect(studio.drafts.at(-1)?.files["patches/patch.toml"]?.inputs).toEqual({ knob: "unipolar" });
});

test("buttons choose together", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await page.getByRole("group", { name: "Scenes" }).getByRole("button", { name: "chorus" }).click();
  await plug(page, "s:hold").click();
  await expect(target(page, "p:3|chord")).toContainText("choose with buttons");
  await target(page, "p:3|chord").click();
  await expect.poll(() => setupOf(studio)?.selectors?.chord_choice_2).toEqual({ hold: 0 });
  // The group is open. Its buttons are found by pressing them.
  await button(page, "Find it by pressing it").click();
  studio.hear("nanoKONTROL", { type: "cc", channel: 1, cc: 35, value: 127 });
  await expect(page.getByLabel("Position of button_1")).toHaveValue("1");
  await page.getByLabel("Position of button_1").selectOption({ label: "seventh (2)" });
  await expect
    .poll(() => setupOf(studio)?.selectors?.chord_choice_2)
    .toEqual({ hold: 0, button_1: 2 });
  await page.getByLabel("Name").fill("chords");
  await page.getByLabel("Name").press("Enter");
  await expect
    .poll(() => setupOf(studio)?.scenes?.chorus?.routes?.[0]?.params)
    .toEqual({ chord: "chords" });
  await button(page, "Delete the group").click();
  await expect.poll(() => Object.keys(setupOf(studio)?.selectors ?? {})).toEqual(["chord_choice"]);
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("a link is made by choosing both ends", async ({ page }) => {
    const studio = new Studio(page);
    await studio.open();
    await button(page, /^volume/).tap();
    await button(page, "Link volume").tap();
    await expect(target(page, "p:1|cutoff")).toBeVisible();
    await expect(button(page, /^keyboard/)).toBeHidden();
    await target(page, "p:1|cutoff").tap();
    await expect.poll(() => verse(studio)?.[0]?.inputs?.cutoff).toBe("volume");
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  });
});
