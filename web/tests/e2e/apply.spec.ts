/** The real server writes the files of a copy. */
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Page, expect, test } from "@playwright/test";
import { PROGRAM } from "../../playwright.config";
import type { Config, FlowFile, Input, Kind, PatchFile } from "../../src/lib/config";
import { makeEndless, reverse } from "../../src/lib/control";
import { type Doc, add, kindOf, readAs, readings, tidy } from "../../src/lib/doc";
import { linesOf, offers } from "../../src/lib/patch";
import { type Way, addInput, bind, liveParam, settle, waysOf } from "../../src/lib/patch-edit";
import { hasRhythm, placesOf, read, settingsOf } from "../../src/lib/settings";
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

/** All the patches with one line that the page can make in two nodes at most,
 * then each setting of theirs in the hands of something else. */
function madePatches(): PatchFile[] {
  const kinds: (Kind | null)[] = ["midi", "unipolar", "bipolar", "on_off", "selector", null];
  const made: PatchFile[] = [];
  const grow = (file: PatchFile, depth: number) => {
    const [line] = linesOf(file);
    if (!line) return;
    if (line.state === "whole") {
      const whole = structuredClone(file);
      settle(whole);
      made.push(whole);
    }
    const place = line.flow.through?.length ?? 0;
    if (!depth) return;
    for (const { node } of offers(file, line.flow, place, true)) {
      const next = structuredClone(file);
      next.flows?.[0]?.through?.push(structuredClone(node));
      grow(next, depth - 1);
    }
  };
  for (const kind of kinds) {
    // The other input is for the calculations.
    for (const other of ["unipolar", "bipolar"] as const) {
      const file: PatchFile = { inputs: { other }, outputs: { out: "midi" } };
      const from = kind && addInput(file, kind, false);
      const flow: FlowFile = { ...(from ? { from } : {}), through: [], to: "out" };
      grow({ ...file, flows: [flow] }, 2);
      // Then the same through a signal.
      if (other === "bipolar") continue;
      for (const to of ["unipolar", "bipolar", "on_off", "selector"] as const) {
        const reads = { selector: "to_program" }[to as string] ?? "to_pitchbend";
        const signals = { signal: to === "selector" ? { type: to, positions: 8 } : to };
        const second = { from: "signal", through: [{ node: reads, channel: 1 }], to: "out" };
        grow({ ...file, signals, flows: [{ ...flow, to: "signal" }, second] }, 1);
      }
    }
  }
  const seen = new Set<string>();
  for (const file of [...made]) {
    for (const [place, node] of (file.flows?.[0]?.through ?? []).entries()) {
      const rhythms = node.node === "arpeggiator" && !hasRhythm(node) ? [{ hits: 3, steps: 8 }] : [];
      const banks = node.node === "to_program" ? [{ bank: [1, 2] }] : [];
      for (const more of [{}, ...rhythms, ...banks]) {
        for (const setting of placesOf({ ...node, ...more })) {
          const now = { ...node, ...more };
          // Those that the page shows.
          const isShown = settingsOf(now).some(({ key }) => key === setting.key);
          if (!isShown && node.in === undefined) continue;
          if (read(now, setting) === undefined) continue;
          for (const way of waysOf(setting) as Way[]) {
            const key = JSON.stringify([node.node, more, setting, way]);
            if (seen.has(key)) continue;
            seen.add(key);
            const next = structuredClone(file);
            const bound = next.flows?.[0]?.through?.[place];
            if (!bound) continue;
            Object.assign(bound, more);
            expect(liveParam(setting, read(bound, setting)).default).toBeDefined();
            bind(next, bound, setting, way, false);
            settle(next);
            made.push(next);
          }
        }
      }
    }
  }
  return made;
}

test("the server accepts all the patches that the page makes", async ({ page }) => {
  await enter(page);
  const made = madePatches();
  expect(made.length).toBeGreaterThan(300);
  const wrong: string[] = [];
  for (let first = 0; first < made.length; first += 100) {
    const some = made.slice(first, first + 100);
    const name = (at: number) => `patches/made-${first + at}.toml`;
    const files = Object.fromEntries(some.map((file, at) => [name(at), file]));
    const { config } = await page.evaluate(
      async (body) => (await fetch("/api/check", { method: "POST", body })).json(),
      JSON.stringify({ from: {}, files }),
    );
    const problems: { file: string; reason: string }[] = config.errors ?? config.warnings;
    for (const { file, reason } of problems) {
      const at = some.findIndex((_, at) => file.endsWith(name(at)));
      // An input for the calculations that do not come is not a mistake.
      if (at >= 0 && !/`other`/.test(reason)) wrong.push(`${reason} ${JSON.stringify(some[at])}`);
    }
  }
  expect(wrong).toEqual([]);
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

test("a patch is made, tried and written, with the real server", async ({ page }) => {
  const patches = join(folder, "demo", "patches");
  const button = (name: string | RegExp) => page.getByRole("button", { name });
  const applied = async () => {
    await button("Apply").click();
    await expect(page.getByText(/^(Draft|Checking…|Applying…)$/)).toHaveCount(0);
    await expect(button("Apply")).toBeDisabled();
  };
  await enter(page);
  await page.getByRole("link", { name: "Patches" }).click();
  await button("New patch").click();
  await button(/^Knob or pedal/).click();
  await button(/^Curve/).click();
  // What comes out of the curve is known before the line is complete.
  const line = page.getByRole("region", { name: "Line 1" });
  await expect(line).toContainText("50%");
  // The middle of a knob is 64 of 127.
  await expect(line).toContainText("21%");
  await button("Add a node here").last().click();
  await button(/^CC/).click();
  const tried = page.getByRole("region", { name: "Try it here" });
  await expect(tried).toContainText("CC 74 = 26");
  await tried.getByRole("slider", { name: "knob" }).fill("1");
  await expect(tried).toContainText("CC 74 = 127");
  await page.getByLabel("Name").fill("soft");
  await page.getByLabel("Name").press("Enter");
  await expect(page).toHaveURL(/#patches\/soft$/);
  await applied();
  expect(readFileSync(join(patches, "soft.toml"), "utf8")).toBe(`[inputs]
knob = "unipolar"

[outputs]
out = "midi"

[[flows]]
from = "knob"
through = [
  { node = "curve", in = [0, 0.5, 1], out = [0, 0.2, 1] },
  { node = "to_cc", cc = 74, channel = 1 },
]
to = "out"
`);

  // Another name keeps the comments, and the routes follow.
  const before = readFileSync(join(patches, "moving-filter.toml"), "utf8");
  await page.getByRole("link", { name: "All the patches" }).click();
  await page.getByRole("link", { name: /^moving-filter/ }).click();
  await page.getByLabel("Name").fill("sweeps");
  await page.getByLabel("Name").press("Enter");
  await applied();
  expect(readFileSync(join(patches, "sweeps.toml"), "utf8")).toBe(before);
  expect(existsSync(join(patches, "moving-filter.toml"))).toBe(false);
  expect(readFileSync(join(folder, "demo", "setup.toml"), "utf8")).toContain('use = "sweeps"');

  await page.getByRole("link", { name: "All the patches" }).click();
  await page.getByRole("link", { name: /^soft/ }).click();
  await button("Delete the patch").click();
  await expect(page.getByRole("link", { name: /^soft/ })).toHaveCount(0);
  await applied();
  expect(existsSync(join(patches, "soft.toml"))).toBe(false);
});
