/** The files as text. */
import { expect, test } from "@playwright/test";
import demo from "../demo.json" with { type: "json" };
import { Studio } from "./studio";

test("a text is checked while it is typed", async ({ page }) => {
  const refused: string[] = [];
  page.on("console", (message) => {
    if (/Content Security Policy/.test(message.text())) refused.push(message.text());
  });
  const studio = new Studio(page);
  await studio.open([], "#files");
  const text = page.getByRole("textbox", { name: "setup.toml" });
  await expect(text).toContainText('start = "verse"');
  // A comment does not look like the rest.
  const colour = (part: string) =>
    text.getByText(part, { exact: true }).evaluate((node) => getComputedStyle(node).color);
  expect(await colour("# Mine.")).not.toBe(await colour("start"));
  expect(refused).toEqual([]);

  const reason = "unknown scene `nowhere`";
  const errors = [{ file: "setup.toml", line: 2, reason }];
  studio.answer = { outdated: [], config: { errors }, texts: {} };
  await text.click();
  await page.keyboard.press("Control+End");
  await page.keyboard.type("x");
  await expect(page.getByRole("status")).toHaveText("1 error");
  await expect(text.locator(".cm-wrong")).toHaveText('start = "verse"');
  const { files, texts, read } = studio.drafts.at(-1) ?? {};
  expect(files).toEqual({});
  expect(texts).toEqual({ "setup.toml": `${studio.texts["setup.toml"]}x` });
  expect(read).toEqual({ "setup.toml": studio.texts["setup.toml"] });

  // The error leads to its line.
  await page.getByRole("button", { name: reason }).click();
  await page.keyboard.type("y");
  await expect(text.locator(".cm-line").nth(1)).toHaveText('ystart = "verse"');

  // The other pages cannot say what is written, but they lead to it.
  await page.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("combobox")).toHaveCount(0);
  await page.getByRole("link", { name: "setup.toml, line 2" }).click();
  await expect(text).toBeVisible();

  studio.answer = { outdated: [], config: demo, texts: {} };
  await page.getByRole("button", { name: "Undo" }).click();
  while (await page.getByRole("button", { name: "Undo" }).isEnabled()) {
    await page.getByRole("button", { name: "Undo" }).click();
  }
  await expect(text.locator(".cm-line").nth(1)).toHaveText('start = "verse"');
  await expect(text).not.toContainText("x");
  await page.getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("combobox").first()).toBeVisible();
});

test("on a phone, the files are in a list to open", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await new Studio(page).open([], "#files/hardware.toml");
  await page.getByRole("combobox", { name: "Files" }).selectOption("patches/chord-bass.toml");
  await expect(page.getByRole("textbox", { name: "patches/chord-bass.toml" })).toBeVisible();
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(390);
});
