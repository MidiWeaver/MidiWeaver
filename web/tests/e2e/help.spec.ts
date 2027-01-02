/** The links to the documentation. */
import { type Page, expect, test } from "@playwright/test";
import { Studio } from "./studio";

const SITE = "https://midiweaver.github.io/MidiWeaver/";
const link = (page: Page, name: string) => page.getByRole("link", { name, exact: true });

test("the question mark follows the page", async ({ page }) => {
  await new Studio(page).open();
  const help = link(page, "Help");
  await expect(help).toHaveAttribute("href", `${SITE}guides/web.html#setup-what-is-connected-to-what`);
  // The draft stays in this tab.
  await expect(help).toHaveAttribute("target", "_blank");
  await page.goto("#files/hardware.toml");
  await expect(help).toHaveAttribute("href", `${SITE}reference/hardware-toml.html`);
});

test("what is open has its help", async ({ page }) => {
  await new Studio(page).open([], "#devices");
  await page.getByRole("button", { name: "Add a USB device" }).click();
  await expect(link(page, "Help: Add a USB device")).toHaveAttribute("href", `${SITE}midi/index.html`);
  await page.getByRole("button", { name: "Add something wired" }).click();
  await page.getByRole("button", { name: /^Button or switch/ }).click();
  await expect(link(page, "Schematic and breadboard")).toHaveAttribute(
    "href",
    `${SITE}hardware/gpio-switches.html`,
  );
  await page.goto("#settings");
  await expect(link(page, "Help: Tempo")).toHaveAttribute("href", `${SITE}guides/tempo.html`);
});
