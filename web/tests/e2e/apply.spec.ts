/** The real server writes the files of a copy. */
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Page, expect, test } from "@playwright/test";
import { PROGRAM } from "../../playwright.config";
import type { Config, Input, Kind } from "../../src/lib/config";
import { makeEndless, reverse } from "../../src/lib/control";
import { type Doc, add, kindOf, readAs, readings, tidy } from "../../src/lib/doc";
import { CALCULATIONS, STEPS, fresh, retyped, split, takes } from "../../src/lib/nodes";
import { adcBus, expander } from "../../src/lib/wiring";
import demo from "../demo.json" with { type: "json" };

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

async function enter(page: Page) {
  await expect(() => page.goto(`http://localhost:${PORT}/#devices`)).toPass();
  await page.getByLabel("Code").fill(execFileSync(PROGRAM, ["web-code"], { env }).toString().trim());
  await page.getByRole("button", { name: "Enter" }).click();
  await expect(page.getByRole("button", { name: "Raspberry Pi" })).toBeVisible();
}

test("the server accepts all that the page makes", async ({ page }) => {
  await enter(page);
  const { files } = demo as unknown as Config;
  const from = { "hardware.toml": files["hardware.toml"] };
  const doc: Doc = structuredClone({ ...from, "setup.toml": files["setup.toml"] });
  const kinds: Record<string, Kind> = {};
  const make = (item: Input) => {
    const name = `made_${Object.keys(kinds).length}`;
    tidy(item);
    add(doc, name, "inputs", item);
    kinds[name] = kindOf(item);
  };
  const usb = { source: "controller", channel: 2 };
  const controls: Input[] = [
    { type: "cc", ...usb, cc: 20, exclusive: true, pickup: true, toggle: true },
    { type: "note", ...usb, note: 40, release: "zero", toggle: true },
    { type: "pitchbend", ...usb, pickup: true },
    { type: "aftertouch", ...usb, pickup: true, toggle: true },
    { type: "program", ...usb },
  ];
  const endless: Input = { type: "cc", ...usb, cc: 21, steps: 32, pickup: true };
  makeEndless(endless, 1, 127);
  reverse(endless);
  // Each way to read each control, with each step that then fits.
  for (const control of [...controls, endless]) {
    for (const as of readings(control)) {
      const read = structuredClone(control);
      readAs(read, as);
      make(structuredClone(read));
      for (const step of STEPS) {
        const node = fresh(step, as, 4);
        if (!takes(node).includes(as)) continue;
        const all = [node];
        if (step === "calc") all.push(...CALCULATIONS.map((node) => ({ node, with: 0.5 })));
        if (step === "zones") all.push(split(node));
        if (step === "zones" || step === "map") {
          all.push(retyped(node, "selector"), retyped(node, "unipolar"), retyped(node, "on_off"));
        }
        for (const node of all) make({ ...structuredClone(read), through: [node] });
      }
    }
  }
  const chip = expander(doc["hardware.toml"]);
  make({ type: "switch", pin: "GPIO5", debounce_ms: 0, toggle: true });
  make({ type: "switch", ...chip, pin: "GPA0" });
  make({ type: "encoder", pins: ["GPIO6", "GPIO13"], clicks_per_pulse: 2, icon: "encoder" });
  make({ type: "encoder", ...chip, pins: ["GPB0", "GPB1"], as: "selector" });
  make({ type: "adc", chip: "mcp3008", bus: adcBus(doc["hardware.toml"]), channel: 3, deadband: 8 });
  add(doc, "din", "inputs", { type: "midi_din" });
  doc["hardware.toml"].locked = true;

  const body = JSON.stringify({ from, files: { "hardware.toml": doc["hardware.toml"] } });
  const { outdated, config } = await page.evaluate(
    async (body) => (await fetch("/api/check", { method: "POST", body })).json(),
    body,
  );
  expect(config.errors).toBeUndefined();
  expect(outdated).toEqual([]);
  expect(Object.keys(kinds).length).toBeGreaterThan(80);
  // The page and the server agree on what each one gives.
  expect(config.inputs).toMatchObject(kinds);
});

test("a draft is written, with the real server", async ({ page }) => {
  const file = join(folder, "demo", "hardware.toml");
  const before = readFileSync(file, "utf8");
  await enter(page);
  const row = (name: string) => page.locator(".row", { hasText: name }).getByRole("button");
  await row("filter_knob").first().click();
  await page.getByLabel("Name").fill("cutoff");
  await page.getByLabel("Name").press("Enter");
  await page.getByRole("button", { name: "Show the file" }).click();
  await expect(page.locator("pre")).toContainText("[inputs.cutoff]");
  expect(readFileSync(file, "utf8")).toBe(before);

  await page.getByRole("button", { name: "Apply" }).click();
  // Once nothing is said of a draft any more, it is written.
  await expect(page.getByText(/^(Draft|Checking…|Applying…)$/)).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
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
