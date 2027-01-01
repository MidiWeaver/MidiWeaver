import { type Page, expect, test } from "@playwright/test";
import demo from "../demo.json" with { type: "json" };
import { DEVICES, Studio } from "./studio";

const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name });
const filter = (page: Page) => button(page, /^moving-filter/);

test("cables join the plugs, whatever the size of the window", async ({ page }) => {
  await new Studio(page).open();
  await expect(filter(page)).toBeVisible();
  /** The ends of the cable of the knob, and the plugs where they should be. */
  const ends = () =>
    page.evaluate(() => {
      const center = (name: string) => {
        const box = document.querySelector(`[data-plug="${name}"]`)?.getBoundingClientRect();
        return box ? [box.x + box.width / 2, box.y + box.height / 2] : [];
      };
      const cables = [...document.querySelectorAll<SVGPathElement>(".cables .cable")];
      const cable = cables.find((path) => path.getAttribute("stroke") === "var(--unipolar)");
      const from = document.querySelector(".cables")?.getBoundingClientRect();
      if (!cable || !from) return null;
      const length = cable.getTotalLength();
      const points = [cable.getPointAtLength(0), cable.getPointAtLength(length)];
      const wanted = [center("s:filter_knob"), center("p:1|cutoff")];
      return points.flatMap(({ x, y }, place) => {
        const [left = 0, top = 0] = wanted[place] ?? [];
        return [Math.round(x + from.x - left), Math.round(y + from.y - top)];
      });
    });
  await expect.poll(ends).toEqual([0, 0, 0, 0]);
  await page.setViewportSize({ width: 1100, height: 700 });
  await expect.poll(ends).toEqual([0, 0, 0, 0]);
  const cables = page.locator(".cables .cable");
  await expect(cables).toHaveCount(10);
});

test("pointing at something shows only what it is linked to", async ({ page }) => {
  await new Studio(page).open();
  const synth = button(page, /^synth/);
  const shown = page.locator(".cables .cable:not(.dim)");
  await expect(shown).toHaveCount(10);
  await button(page, /^kick_button picks 2 taken/).hover();
  await expect(shown).toHaveCount(2);
  await synth.hover();
  await expect(shown).toHaveCount(8);
  await filter(page).click();
  await page.mouse.move(0, 0);
  await expect(filter(page)).toHaveAttribute("aria-pressed", "true");
  await expect(shown).toHaveCount(6);
  await button(page, "Show everything").click();
  await expect(shown).toHaveCount(10);
});

test("the values move with the controls", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  const knob = button(page, /^filter_knob/);
  await expect(knob).toContainText("CC 16");
  studio.live({ values: { filter_knob: 0.62, kick_button: true } });
  await expect(knob).toContainText("62%");
  await expect(button(page, /^kick_button on/)).toBeVisible();
  // Then what it is comes back, unless it is chosen.
  await expect(knob).toContainText("CC 16", { timeout: 4000 });
  await knob.click();
  await expect(knob).toContainText("62%");
});

test("the page follows the scene, and can change it", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  const scene = (name: string) => page.getByRole("group", { name: "Scenes" }).getByRole("button", { name });
  await expect(scene("verse")).toHaveAttribute("aria-pressed", "true");
  studio.live({ scene: "chorus" });
  await expect(scene("chorus")).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText("Started by button_2.")).toBeVisible();
  // Whoever looks at another one stays there.
  await scene("Every scene").click();
  studio.live({ scene: "verse" });
  await expect(scene("On stage verse")).toBeVisible();
  await expect(scene("Every scene")).toHaveAttribute("aria-pressed", "true");
  await scene("chorus").click();
  await button(page, "Switch to chorus").click();
  await button(page, "Panic").click();
  const asked = () => studio.asked.filter(({ call }) => call !== "devices");
  await expect.poll(asked).toEqual([{ call: "scene", name: "chorus" }, { call: "panic" }]);
  studio.tell({ failed: "MidiWeaver is stopping" });
  await expect(page.getByRole("alert")).toContainText("MidiWeaver is stopping");
});

test("what is wrong is said", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await expect(page.getByText("selector `chord_choice` is never used")).toBeVisible();
  const engine = { runs: true, problem: null, devices: { ...DEVICES, "input keyboard": null } };
  studio.tell({ engine });
  await expect(button(page, "keyboard unplugged")).toBeVisible();
  const errors = [{ file: "patches/bass.toml", line: 3, reason: "unknown node `x`" }];
  studio.tell({ config: { errors } });
  await expect(page.getByText("patches/bass.toml, line 3")).toBeVisible();
  await expect(filter(page)).toHaveCount(0);
  studio.tell({ config: demo });
  await expect(filter(page)).toBeVisible();
  studio.close();
  await expect(page.getByRole("status")).toHaveText("Connection lost. Trying again…");
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("the load tells what is late", async ({ page }) => {
  const studio = new Studio(page);
  await studio.open();
  await expect(button(page, /^CPU/)).toHaveText(/12%\s*Outputs\s*on time/);
  const cpu = { engine: 2, web: 1, system: 9, cores: 4 };
  const outputs = {
    drums: { rate: 3, cable: null, late: null },
    synth: { rate: 900, cable: 1, late: 0.42 },
  };
  studio.tell({ load: { cpu, outputs } });
  await button(page, /^CPU/).click();
  await expect(page.getByText("Engine, 8.0% of one core")).toBeVisible();
  await expect(page.getByText("A DIN cable gets more messages")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByText("A DIN cable gets more messages")).toHaveCount(0);
});

test("a browser keeps its language and its look", async ({ page }) => {
  await new Studio(page).open();
  const languages = button(page, "Language");
  await languages.click();
  await expect(button(page, "English")).toHaveAttribute("aria-current", "true");
  await page.keyboard.press("Escape");
  await expect(button(page, "Français")).toHaveCount(0);
  await languages.click();
  await button(page, "Français").click();
  await expect(button(page, "Français")).toHaveCount(0);
  await button(page, "Passer en sombre").click();
  await page.reload();
  await expect(page.getByText("Lancée par button_1.")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "fr");
  await expect(page.locator("html")).toHaveAttribute("data-look", "dark");
});

test("only the language of the page is loaded, and another one when it is chosen", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    const [, language] = request.url().match(/\/assets\/(en|fr)-[^/]*\.js$/) ?? [];
    if (language) asked.push(language);
  });
  await new Studio(page).open();
  await expect(button(page, "Language")).toBeVisible();
  expect(asked).toEqual(["en"]);

  // The Pi does not answer.
  await page.route("**/assets/fr-*.js", (route) => route.abort());
  await button(page, "Language").click();
  await button(page, "Français").click();
  await expect(page.getByRole("alert")).toHaveText("This language cannot be read.");
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await page.unroute("**/assets/fr-*.js");
  // With the keyboard.
  await button(page, "Language").focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveCount(0);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(button(page, "Français")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(button(page, "Langue")).toBeFocused();
  await expect(page.locator("html")).toHaveAttribute("lang", "fr");
});

test.describe("in another language", () => {
  test.use({ locale: "fr-CA" });

  test("the page speaks the language of the browser", async ({ page }) => {
    await new Studio(page).open();
    await expect(button(page, "Langue")).toBeVisible();
  });
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("a list replaces the cables", async ({ page }) => {
    await new Studio(page).open();
    await expect(page.locator(".cables")).toHaveCount(0);
    await expect(page.locator(".route", { hasText: "to_cc" })).toContainText("← pedal");
    const wide = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(wide).toBe(390);
    await button(page, /^kick_button picks 2 taken/).tap();
    await expect(filter(page)).toBeHidden();
    await expect(button(page, /^Note to_note/)).toBeVisible();
    await expect(page.getByRole("heading", { name: "Channel 10" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "The whole device" })).toBeHidden();
    await button(page, "Show everything").tap();
    await expect(filter(page)).toBeVisible();
  });
});
