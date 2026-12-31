import { execFileSync } from "node:child_process";
import { expect, test } from "@playwright/test";
import { PROGRAM, STATE } from "../../playwright.config";

test("the code opens the page, with the real server", async ({ page }) => {
  const complaints: string[] = [];
  page.on("console", (message) => {
    // The browser reports each refusal of the server too.
    if (message.type() === "error" && !message.text().includes("401")) {
      complaints.push(message.text());
    }
  });
  await page.goto("/");
  const code = page.getByLabel("Code");
  await code.fill("aaaa-aaaa");
  await page.getByRole("button", { name: "Enter" }).click();
  await expect(page.getByRole("alert")).toHaveText("This is not the code.");
  await expect(page.getByRole("button", { name: "Panic" })).toHaveCount(0);

  const env = { ...process.env, XDG_STATE_HOME: STATE };
  await code.fill(execFileSync(PROGRAM, ["web-code"], { env }).toString().trim().toUpperCase());
  await page.getByRole("button", { name: "Enter" }).click();
  await expect(page.getByRole("button", { name: /^moving-filter/ })).toBeVisible();
  await expect(page.getByRole("status")).toHaveText("The engine is not running: nothing plays.");
  await expect(page.getByRole("button", { name: "Panic" })).toBeDisabled();

  // It is asked once.
  await page.reload();
  await expect(page.getByRole("button", { name: /^moving-filter/ })).toBeVisible();
  expect(complaints).toEqual([]);
});
