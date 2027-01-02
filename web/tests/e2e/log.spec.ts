import { type Page, expect, test } from "@playwright/test";
import { DEVICES, Studio } from "./studio";

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const log = (page: Page) => page.getByRole("region", { name: "Log" });
const rows = (page: Page) => log(page).locator("tbody tr");
/** A key, and the chord that it makes. */
const chord = (at: number, value: number) => {
  const note = { type: "note", channel: 1, value, at };
  return [
    { ...note, note: 60, from: "keyboard" },
    ...[60, 64, 67].map((each) => ({ ...note, note: each, to: "synth", follows: true })),
  ];
};
const kick = (at: number) => ({
  type: "note", channel: 10, note: 36, value: 127, at, to: "drums", by: "delay", lost: true,
});
const asked = (studio: Studio) => studio.asked.filter(({ call }) => call === "log").map(({ on }) => on);

test("the log shows what comes in and what goes out", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await expect(button(page, "Log")).toBeVisible();
  expect(asked(studio)).toEqual([]);
  await button(page, "Log").click();
  await expect.poll(() => asked(studio)).toEqual([true]);
  await expect(log(page)).toContainText("Nothing yet.");
  const engine = { runs: true, problem: null, devices: { ...DEVICES, "output drums": null } };
  studio.tell({ engine });
  studio.tell({ log: [...chord(10, 100), kick(11)] });
  await expect(rows(page)).toHaveCount(3);
  await expect(rows(page).nth(0)).toContainText(/\+1\ss\s*by Delay\s+to drums\s*10\s*Note on C1/);
  await expect(rows(page).nth(0)).toContainText("not sent");
  await expect(rows(page).nth(1)).toContainText("from keyboard");
  await expect(rows(page).nth(2)).toContainText(/to synth\s*1\s*Note on C3 E3 G3/);
  await expect(log(page)).toContainText("3 notes held on synth: C3 E3 G3.");
  // What is not shown is still there.
  await button(page, "drums, unplugged").click();
  await expect(rows(page)).toHaveCount(2);
  await button(page, "drums, unplugged").click();
  await button(page, "Filters").click();
  await log(page).getByLabel("Channel").selectOption("10");
  await expect(rows(page)).toHaveCount(1);
  await expect(button(page, "Filters (1)")).toBeVisible();
  await log(page).getByLabel("Channel").selectOption("All");
  await button(page, "Notes").click();
  await expect(log(page)).toContainText("Nothing matches");
  await button(page, "Notes").click();

  await button(page, "Pause").click();
  studio.tell({ log: chord(12, 0) });
  await expect(button(page, "Resume (4)")).toBeVisible();
  await expect(rows(page)).toHaveCount(3);
  await button(page, "Resume (4)").click();
  await expect(rows(page)).toHaveCount(5);
  await expect(log(page)).toContainText("No note is held.");
  await button(page, "Clear").click();
  await expect(rows(page)).toHaveCount(0);
  await button(page, "Close the log").click();
  await expect(log(page)).toHaveCount(0);
  await expect.poll(() => asked(studio)).toEqual([true, false]);
});

test("the log of one device opens from its name, and stays from page to page", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await button(page, "Log of synth").click();
  await expect(button(page, "synth")).toHaveAttribute("aria-pressed", "true");
  await expect(log(page).getByRole("button", { pressed: true })).toHaveText(["synth"]);
  studio.tell({ log: chord(10, 100) });
  await expect(rows(page)).toHaveCount(1);
  await page.getByRole("link", { name: "Devices" }).click();
  await expect(rows(page)).toHaveCount(1);
  await expect(button(page, "Log of synth")).toHaveAttribute("aria-pressed", "true");
  await button(page, "Log of Raspberry Pi").click();
  await expect(log(page).getByRole("button", { pressed: true })).toHaveText(["Raspberry Pi"]);
  await button(page, "Log of synth").click();
  // In a patch, it takes the place of the trial.
  await page.goto("/#patches/chord-bass");
  await expect(rows(page)).toHaveCount(1);
  await expect(button(page, "Play C3")).toHaveCount(0);
  await button(page, "Try it here").click();
  await expect(button(page, "Play C3")).toBeVisible();
  await expect(log(page)).toHaveCount(0);
  await log(page).or(button(page, "Log")).click();
  await expect(log(page)).toContainText("Nothing yet.");
  // On stage, nobody reads it.
  studio.tell({ stage: { on: true, switch: null } });
  await expect(log(page)).toHaveCount(0);
  await expect.poll(() => asked(studio).at(-1)).toBe(false);
});

test("the log keeps its height, and can be copied", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await button(page, "Log").click();
  const height = () => log(page).evaluate((panel) => panel.clientHeight);
  const edge = page.getByRole("separator", { name: "Height of the log" });
  const box = await edge.boundingBox();
  if (!box) throw new Error("no edge");
  await page.mouse.move(700, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(700, 400, { steps: 3 });
  await page.mouse.up();
  expect(await height()).toBe(500);
  await edge.press("ArrowDown");
  expect(await height()).toBe(476);
  await page.reload();
  await button(page, "Log").click();
  expect(await height()).toBe(476);
  studio.tell({ log: chord(10, 100) });
  // A page of a Pi does not come by HTTPS.
  await page.evaluate(() => {
    Object.defineProperty(window, "isSecureContext", { value: false });
    document.addEventListener("copy", () => {
      document.title = getSelection()?.toString() || (document.activeElement as HTMLTextAreaElement).value;
    });
  });
  await button(page, "Copy").click();
  await expect(button(page, "Copied")).toBeVisible();
  await expect(page).toHaveTitle(/from keyboard channel 1 Note on C3 velocity 100.*↳ to synth/);
});

test("the oldest lines come when one goes down to them", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await button(page, "Log").click();
  const many = Array.from({ length: 300 }, (_, at) => ({ ...chord(at, 100)[0], channel: (at % 16) + 1 }));
  studio.tell({ log: many });
  await expect(rows(page)).toHaveCount(80);
  await rows(page).last().scrollIntoViewIfNeeded();
  await expect(rows(page)).toHaveCount(160);
  await rows(page).first().scrollIntoViewIfNeeded();
  await log(page).locator(".lines").evaluate((lines) => lines.scrollTo(0, 0));
  await expect(rows(page)).toHaveCount(80);
});

test("the log fills a phone", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const studio = new Studio(page);
  await studio.open();
  await button(page, "Log").click();
  studio.tell({ log: chord(10, 100) });
  const items = log(page).getByRole("listitem");
  await expect(items).toHaveCount(2);
  await log(page).getByLabel("Devices").selectOption("Everything sent");
  await expect(items).toHaveCount(1);
  await log(page).getByLabel("Devices").selectOption("from keyboard");
  await expect(items).toContainText(["from keyboard"]);
  const width = () => page.evaluate(() => document.documentElement.scrollWidth);
  expect(await width()).toBe(390);
  await button(page, "Close the log").click();
  await expect(button(page, "Log")).toBeVisible();
});
