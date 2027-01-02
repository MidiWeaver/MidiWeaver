/** The real server writes the files of a copy. */
import { type ChildProcess, execFileSync, spawn } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Page, expect, test } from "@playwright/test";
import { PROGRAM } from "../../playwright.config";
import type { Config, FlowFile, Input, Kind, PatchFile, Sent } from "../../src/lib/config";
import { makeEndless, reverse } from "../../src/lib/control";
import * as clock from "../../src/lib/clock";
import {
  type Doc,
  add,
  ccReads,
  fits,
  followed,
  kindOf,
  readAs,
  readings,
  routesOf,
  tidy,
} from "../../src/lib/doc";
import { Sends, drafted, holes } from "../../src/lib/drafted";
import * as routes from "../../src/lib/routes";
import * as scenes from "../../src/lib/scenes";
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
  await expect(page.getByRole("button", { name: "Raspberry Pi", exact: true })).toBeVisible();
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
      const channels = node.node.startsWith("from_") ? [{ channel: 2 }] : [];
      for (const more of [{}, ...rhythms, ...banks, ...channels]) {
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

/** Setups that the page can make, with what is left to do in them. */
function madeSetups(config: Config): Record<string, Doc> {
  const made: Record<string, Doc> = {};
  const make = (what: string, change: (doc: Doc) => void) => {
    const doc: Doc = structuredClone(config.files);
    change(doc);
    made[what] = doc;
  };
  const kinds = routes.kindsOf(config.files);
  for (const [name, kind] of Object.entries(kinds)) {
    for (const use of routes.patchesFor(config.files, kind, config)) {
      make(`${name} into ${use}`, (doc) => {
        const place = routes.addRoute(doc, null, routes.newRoute(doc, use, name, "synth", config));
        const route = place && routes.routeAt(doc, place);
        if (!route) throw new Error(use);
        // What the page says is missing is then linked or set.
        for (const end of routes.endsOf(doc, route, "inputs", config)) {
          const [fitting] = Object.keys(kinds).filter((name) => fits(kinds[name] ?? "midi", end.kind));
          if (end.names.length || end.optional || !fitting) continue;
          routes.plugIn(doc, route, "inputs", end.name, fitting, config);
        }
      });
    }
    // Each parameter that a control can move.
    for (const use of ["to_note", "chord-bass"]) {
      for (const [param, about] of Object.entries(routes.paramsOf(config.files, use))) {
        const wants = followed(about);
        if (!wants || !fits(kind, wants)) continue;
        make(`${name} moves ${param} of ${use}`, (doc) => {
          const source = use === "to_note" ? "hold" : "keyboard";
          const route = routes.newRoute(doc, use, source, "drums", config);
          routes.plugIn(doc, route, "params", param, name, config);
          routes.addRoute(doc, "verse", route);
        });
      }
    }
  }
  make("a route without its links", (doc) => {
    routes.addRoute(doc, null, routes.newRoute(doc, "moving-filter", null, null, config));
  });
  make("a group", (doc) => {
    const group = routes.addGroup(doc, "choice");
    for (const button of routes.buttonsOf(doc)) routes.addButton(doc, group, button, 3);
  });
  make("a group without buttons", (doc) => void routes.addGroup(doc, "choice"));
  make("a group less", (doc) => routes.dropGroup(doc, "chord_choice", config));
  make("an empty scene", (doc) => scenes.addScene(doc, "bridge", null));
  make("the copy of a scene", (doc) => {
    scenes.addScene(doc, "bridge", "chorus");
    scenes.setButton(doc, "bridge", "hold");
    scenes.renameScene(doc, "verse", "intro");
  });
  make("a scene less", (doc) => scenes.dropScene(doc, "verse"));
  make("no scene", (doc) => {
    for (const scene of ["verse", "chorus"]) scenes.dropScene(doc, scene);
  });
  make("one control for the scenes", (doc) => {
    scenes.setOne(doc, true);
    scenes.setPicker(doc, { from: "chord_knob" });
    scenes.dropScene(doc, "verse");
  });
  make("no control for the scenes", (doc) => scenes.setOne(doc, true));
  make("things to send", (doc) => {
    const cc = Object.fromEntries(
      Array.from({ length: 128 }, (_, cc) => cc).flatMap((cc) => {
        const kind = ccReads(cc);
        if (kind === null || kind === "selector") return [];
        return [[cc, kind === "on_off" ? true : kind === "bipolar" ? -1 : 0.123]];
      }),
    );
    scenes.setSends(doc, "verse", [{ to: ["synth", "drums"], channel: 2, bank: [63, 0], cc }]);
    for (const left of scenes.leftBy(doc["setup.toml"], "chorus")) scenes.sendToo(doc, "chorus", left);
  });
  make("nothing to send", (doc) => scenes.setSends(doc, null, [{ to: "synth", channel: 1 }]));
  for (const mode of clock.MODES) {
    make(`a tempo from ${mode}`, (doc) => {
      clock.setMode(doc, mode, mode === "knob" ? "volume" : "keyboard");
      clock.setFollowers(doc, ["synth", "drums"]);
    });
    if (mode === "none") continue;
    make(`a tempo from ${mode}, not chosen`, (doc) => clock.setMode(doc, mode));
  }
  return made;
}

test("the server accepts all the setups that the page makes", async ({ page }) => {
  await enter(page);
  const applied = demo as unknown as Config;
  const made = madeSetups(applied);
  expect(Object.keys(made).length).toBeGreaterThan(50);
  const drafts = Object.entries(made).map(([what, doc]) => ({ what, doc }));
  const answers: { errors?: { reason: string }[]; inputs: Config["inputs"]; routes: Config["routes"] }[] =
    await page.evaluate(async (all) => {
      const check = async (body: string) =>
        (await (await fetch("/api/check", { method: "POST", body })).json()).config;
      const answers = [];
      for (const body of all) answers.push(await check(body));
      return answers;
    }, drafts.map(({ doc }) => JSON.stringify({ from: {}, files: { "setup.toml": doc["setup.toml"] } })));
  const wrong: string[] = [];
  for (const [at, { what, doc }] of drafts.entries()) {
    const answer = answers[at];
    const left = holes(doc, applied);
    const errors = answer?.errors?.map(({ reason }) => reason) ?? [];
    // The page knows by itself what is missing, and nothing else is wrong.
    if (left > 0 !== errors.length > 0) wrong.push(`${what}: ${left} left, ${errors}`);
    if (!answer || errors.length) continue;
    const drawn = drafted(doc, applied, new Sends());
    expect(drawn.inputs, what).toEqual(answer.inputs);
    expect(drawn.routes.map(({ scene }) => scene).toSorted(), what).toEqual(
      answer.routes.map(({ scene }) => scene).toSorted(),
    );
    // What a patch of the system sends is known without the server.
    const uses = routesOf(doc["setup.toml"]).flatMap((each) => each.routes.map(routes.useOf));
    for (const [place, route] of drawn.routes.entries()) {
      if (!["thru", "set_channel", "to_cc", "to_note"].includes(uses[place] ?? "")) continue;
      const same = answer.routes.filter(({ scene }) => scene === route.scene);
      const own = drawn.routes.filter(({ scene }) => scene === route.scene).indexOf(route);
      const plain = (sent: Sent[] = []) => sent.map(({ reads: _, ...rest }) => rest);
      expect(plain(route.sends), what).toEqual(plain(same[own]?.sends));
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

test("a setup is changed and written, with the real server", async ({ page }) => {
  const file = join(folder, "demo", "setup.toml");
  const before = readFileSync(file, "utf8");
  const button = (name: string | RegExp) => page.getByRole("button", { name });
  await enter(page);
  await page.getByRole("link", { name: "Setup" }).click();
  await button("New scene").click();
  await page.getByLabel("Name of the scene").fill("bridge");
  await button("Create").click();
  await page.locator('[data-plug="s:volume"] .grab').click();
  await page.locator('[data-target="x:synth"]').getByRole("button").first().click();
  await button(/^CC to_cc/).click();
  await button("Add something to send").click();
  await page.getByLabel("What starts it").last().selectOption("hold");
  await button("Apply").click();
  await expect(page.getByText(/^(Draft|Checking…|Applying…)$/)).toHaveCount(0);
  await expect(button("Apply")).toHaveCount(0);
  const after = readFileSync(file, "utf8");
  // Nothing else has moved, comments included.
  const old = before.trimEnd().split("\n");
  expect(old.filter((line) => !after.includes(line) && !line.startsWith("scene ="))).toEqual([]);
  expect(after).toContain('scene = { verse = "button_1", chorus = "button_2", bridge = "hold" }');
  expect(after.slice(after.indexOf("[[scenes.bridge"))).toBe(`[[scenes.bridge.routes]]
from = "volume"
use = "to_cc"
params = { cc = 7, channel = 1 }
to = "synth"

[[scenes.bridge.send]]
to = "synth"
channel = 1
program = 0
`);
  // It is still the scene that one looks at, after the others.
  await expect(page.getByRole("group", { name: "Scenes" }).getByRole("button")).toHaveText([
    "Every scene",
    "verse",
    "chorus",
    "bridge",
    "New scene",
  ]);
  await expect(page.getByText("Started by hold.")).toBeVisible();
});

/** What is said of a draft disappears once it is written. */
async function apply(page: Page) {
  await expect(page.getByRole("button", { name: "Apply" })).toBeEnabled();
  await page.getByRole("button", { name: "Apply" }).click();
  await expect(page.getByText(/^(Draft|Checking…|Applying…)$/)).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
}
const go = (page: Page, hash: string) => page.evaluate((hash) => void (location.hash = hash), hash);

test("a text is written as it is typed, with the real server", async ({ page }) => {
  const file = join(folder, "demo", "setup.toml");
  // The ends of lines of Windows stay.
  const before = readFileSync(file, "utf8").replaceAll("\n", "\r\n");
  writeFileSync(file, before);
  await enter(page);
  await go(page, "#files/setup.toml");
  const text = page.getByRole("textbox", { name: "setup.toml" });
  await text.click();
  await page.keyboard.press("Control+Home");
  await page.keyboard.type("# By   hand.\n");
  await apply(page);
  expect(readFileSync(file, "utf8")).toBe(`# By   hand.\r\n${before}`);
  await expect(text).toContainText("# By hand.");

  // What the other pages change goes into the same text.
  await text.click();
  await page.keyboard.press("Control+Home");
  await page.keyboard.type("# Again.\n");
  await go(page, "#settings");
  await page.getByRole("button", { name: /setup.toml$/ }).click();
  await expect(page.locator("pre")).toContainText("# Again.");
  await page.getByRole("region", { name: "At startup" }).getByRole("radio", { name: "chorus" }).check();
  await expect(page.locator("pre")).toContainText('start = "chorus"');
  await go(page, "#files/setup.toml");
  await expect(text).toContainText('start = "chorus"');
  await apply(page);
  const after = readFileSync(file, "utf8");
  expect(after).toContain("# Again.");
  expect(after).toContain('start = "chorus"');

  // Someone else changes no more than a comment.
  await text.click();
  await page.keyboard.press("Control+Home");
  await page.keyboard.type("# Lost.\n");
  writeFileSync(file, `# Other.\n${after}`);
  await expect(page.getByRole("alert")).toContainText("Nothing was overwritten");
  await expect(page.getByRole("button", { name: "Apply" })).toBeDisabled();
  expect(readFileSync(file, "utf8")).toBe(`# Other.\n${after}`);
  await page.getByRole("button", { name: "Drop the draft" }).click();
  await expect(text).toContainText("# Other.");
  await expect(text).not.toContainText("# Lost.");
});

test("a patch that gets another name keeps its text, with the real server", async ({ page }) => {
  await enter(page);
  await go(page, "#files/patches/chord-bass.toml");
  await page.getByRole("textbox", { name: "patches/chord-bass.toml" }).click();
  await page.keyboard.press("Control+Home");
  await page.keyboard.type("# By hand.\n");
  await expect(page.getByRole("button", { name: "Apply" })).toBeEnabled();
  await go(page, "#patches/chord-bass");
  for (const name of ["one", "two"]) {
    await page.getByLabel("Name").first().fill(name);
    await page.getByLabel("Name").first().press("Enter");
    await expect(page).toHaveURL(new RegExp(`#patches/${name}$`));
  }
  await apply(page);
  expect(readFileSync(join(folder, "demo", "patches", "two.toml"), "utf8")).toMatch(/^# By hand\./);
  expect(existsSync(join(folder, "demo", "patches", "chord-bass.toml"))).toBe(false);
});

test("files with errors are corrected, with the real server", async ({ page }) => {
  await enter(page);
  const names = ["hardware.toml", "setup.toml"];
  const files = names.map((name) => join(folder, "demo", name));
  const before = files.map((file) => readFileSync(file, "utf8"));
  files.forEach((file, at) => writeFileSync(file, `[[wrong\n${before[at]}`));
  await page.reload();
  await expect(page.getByText("The configuration has errors")).toBeVisible();
  await page.getByRole("link", { name: "hardware.toml, line 1" }).click();
  for (const name of names) {
    const text = page.getByRole("textbox", { name });
    await go(page, `#files/${name}`);
    await expect(text.locator(".cm-wrong")).toHaveText("[[wrong");
    await text.click();
    await page.keyboard.press("Control+Home");
    for (let i = 0; i < 8; i++) await page.keyboard.press("Delete");
  }
  await apply(page);
  expect(files.map((file) => readFileSync(file, "utf8"))).toEqual(before);
  await go(page, "#devices");
  await expect(page.getByRole("button", { name: "Raspberry Pi", exact: true })).toBeVisible();
});
