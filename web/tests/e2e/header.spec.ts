import { expect, test } from "@playwright/test";
import { Studio } from "./studio";

/** The longest texts, with the buttons of the draft. */
for (const locale of ["en", "fr"]) {
  test.describe(locale, () => {
    test.use({ locale });
    test("the header stays on one line beside the panels", async ({ page }) => {
      await new Studio(page).open([], "#devices");
      for (const width of [1080, 1160, 1250, 1260, 1500, 1510]) {
        await page.setViewportSize({ width, height: 860 });
        expect((await page.locator("header").boundingBox())?.height, `${width}`).toBeLessThan(80);
      }
    });
  });
}
