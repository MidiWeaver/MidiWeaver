import { expect, test } from "@playwright/test";
import { Studio } from "./studio";

/** The longest texts, with the buttons of the draft. */
for (const locale of ["en", "fr"]) {
  test.describe(locale, () => {
    test.use({ locale });
    test("the header stays on one line beside the panels", async ({ page }) => {
      await new Studio(page).open([], "#devices");
      for (const width of [1080, 1151, 1280, 1281, 1500, 1501, 1599, 1600]) {
        await page.setViewportSize({ width, height: 860 });
        expect((await page.locator("header").boundingBox())?.height, `${width}`).toBeLessThan(80);
      }
    });
  });
}

test("the logo has the name where there is room for it", async ({ page }) => {
  await new Studio(page).open([], "#devices");
  const logo = page.getByRole("img", { name: "MidiWeaver" });
  const shown = () => logo.evaluate((image: HTMLImageElement) => image.currentSrc);
  await page.setViewportSize({ width: 1600, height: 860 });
  await expect.poll(shown).toContain("midiweaver-logo");
  await page.setViewportSize({ width: 1280, height: 860 });
  await expect.poll(shown).toContain("midiweaver-icon");
  await expect.poll(() => logo.evaluate((image: HTMLImageElement) => image.naturalWidth)).toBeGreaterThan(0);
  await page.setViewportSize({ width: 390, height: 860 });
  await expect(logo).toBeHidden();
});

test("the page that asks for the code has the logo with the name", async ({ page }) => {
  await page.route("**/api/session", (route) => route.fulfill({ status: 401 }));
  await page.setViewportSize({ width: 360, height: 740 });
  await page.goto("/");
  await expect(page.getByLabel("Code")).toBeVisible();
  const logo = page.getByRole("img", { name: "MidiWeaver" });
  await expect(logo).toBeVisible();
  expect(await logo.evaluate((image: HTMLImageElement) => image.currentSrc)).toContain("midiweaver-logo");
  expect((await page.locator("header").boundingBox())?.height).toBeLessThan(80);
});
