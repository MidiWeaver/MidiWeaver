/** The real server writes the files of a copy. */
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { PROGRAM } from "../../playwright.config";

const PORT = 8182;
let folder = "";
let server: ChildProcess;
let env: NodeJS.ProcessEnv;

test.beforeAll(() => {
  folder = mkdtempSync(join(tmpdir(), "midiweaver-"));
  cpSync("tests/demo", join(folder, "demo"), { recursive: true });
  env = { ...process.env, XDG_STATE_HOME: folder, XDG_RUNTIME_DIR: folder };
  const options = ["web", join(folder, "demo"), "--port", `${PORT}`, "--page", "dist"];
  server = spawn(PROGRAM, options, { env });
});
test.afterAll(() => {
  server.kill();
  rmSync(folder, { recursive: true });
});

test("a draft is written, with the real server", async ({ page }) => {
  const file = join(folder, "demo", "hardware.toml");
  const before = readFileSync(file, "utf8");
  await expect(() => page.goto(`http://localhost:${PORT}/#devices`)).toPass();
  await page.getByLabel("Code").fill(execFileSync(PROGRAM, ["web-code"], { env }).toString().trim());
  await page.getByRole("button", { name: "Enter" }).click();
  const row = (name: string) => page.locator(".row", { hasText: name }).getByRole("button");
  await row("filter_knob").first().click();
  await page.getByLabel("Name").fill("cutoff");
  await page.getByLabel("Name").press("Enter");
  await page.getByRole("button", { name: "Show the file" }).click();
  await expect(page.locator("pre")).toContainText("[inputs.cutoff]");
  expect(readFileSync(file, "utf8")).toBe(before);

  await page.getByRole("button", { name: "Apply" }).click();
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
  await expect(page.getByText("Draft", { exact: true })).toHaveCount(0);
  // The rest of the file is as it was, with its comments.
  expect(readFileSync(file, "utf8")).toBe(before.replaceAll("filter_knob", "cutoff"));
  expect(readFileSync(join(folder, "demo", "setup.toml"), "utf8")).toContain("cutoff");

  // Someone else changes the file, during another draft.
  await row("cutoff").last().click();
  await expect(page.getByRole("button", { name: "Apply" })).toBeEnabled();
  const other = `${readFileSync(file, "utf8")}\n# A note.\n[inputs.other]\ntype = "switch"\npin = "GPIO4"\n`;
  writeFileSync(file, other);
  await expect(page.getByRole("alert")).toContainText("Nothing was overwritten");
  expect(readFileSync(file, "utf8")).toBe(other);
  await page.getByRole("button", { name: "Drop the draft" }).click();
  await expect(row("other")).toBeVisible();
});
