import { expect, test } from "vitest";
import { type Texts, check, codes, complete, read } from "../../languages";
import { SLOTS } from "../../src/lib/slots";
import { languages, load, pick } from "../../src/lib/words";

const english = read("en");
/** Those that are never left behind. */
const WHOLE = ["en", "fr"];

test.each(codes())("the file of the language %s is right", (code) => {
  expect(Intl.getCanonicalLocales(code)).toEqual([code]);
  const { wrong, missing } = check(code, english, read(code));
  expect(wrong, `web/src/languages/${code}.json`).toEqual([]);
  if (WHOLE.includes(code)) {
    expect(missing, `web/src/languages/${code}.json`).toEqual([]);
  } else if (missing.length) {
    // It is shown in English.
    const text = `${missing.length} texts are not translated yet: ${missing.join(", ")}`;
    const isOnGithub = process.env.GITHUB_ACTIONS === "true";
    process.stdout.write(
      isOnGithub ? `\n::warning file=web/src/languages/${code}.json::${text}\n` : `\n${code}: ${text}\n`,
    );
  }
});

test("the code completes the texts that ask for it, and no other", () => {
  const compare = (texts: Texts, slots: object, path = "") => {
    for (const key of Object.keys(slots)) expect(texts, path + key).toHaveProperty(key);
    for (const [key, text] of Object.entries(texts)) {
      const names = (slots as Record<string, object>)[key];
      if (typeof text === "object" && !Array.isArray(text) && !Array.isArray(names)) {
        compare(text, names ?? {}, `${path}${key}.`);
        continue;
      }
      const asked = [...JSON.stringify(text).matchAll(/\{(\w+)\}/g)].map(([, name]) => name);
      for (const name of asked) expect(names ?? [], path + key).toContain(name);
    }
  };
  compare(english, SLOTS);
});

test("the mistakes of a translation are found", () => {
  const source: Texts = {
    title: "Title",
    open: "Open {name}",
    count: { one: "{count} route", other: "{count} routes" },
    pair: ["Name", "Help"],
    group: { in: "In", out: "Out" },
  };
  const problems = (texts: Texts, code = "pl") => check(code, source, texts);
  const right = {
    title: "Tytuł",
    open: "{name}: otwórz",
    count: { one: "Trasa", few: "{count} trasy", many: "{count} tras", other: "{count} trasy" },
    pair: ["Nazwa", "Pomoc"],
    group: { in: "We", out: "Wy" },
  };
  expect(problems(right)).toEqual({ wrong: [], missing: [] });
  expect(problems({ count: "{count}", group: { in: "We" } })).toEqual({
    wrong: [],
    missing: ["title", "open", "pair", "group.out"],
  });
  expect(problems({ ...right, group: undefined as never }).missing).toEqual(["group.in", "group.out"]);
  const { wrong } = problems(
    {
      title: "{count}",
      titel: "Titel",
      open: "Öffnen {nmae}",
      count: { one: "1", few: "2", other: "3" },
      pair: ["Name"],
      group: { in: ["In"], out: "Aus", up: "Auf" },
    },
    "de",
  );
  expect(wrong).toEqual([
    "titel is not a text of the page",
    "title cannot contain {count}",
    "open must contain {name}",
    "open cannot contain {nmae}",
    'count: this language has no plural "few", only one, other',
    "pair must be a list of 2 texts",
    "group.up is not a text of the page",
    "group.in must be a text",
  ]);
  // What is missing is in English.
  expect(complete(source, { title: "Titel", group: { out: "Aus" } })).toEqual({
    ...source,
    title: "Titel",
    group: { in: "In", out: "Aus" },
  });
});

test("each language is listed in its own words", () => {
  expect(languages).toContainEqual({ code: "fr", name: "Français" });
  expect(languages.map(({ code }) => code)).toEqual(codes().toSorted());
});

test("numbers, lists and plurals follow the language", async () => {
  const [en, fr] = [await load("en"), await load("fr")];
  expect([en.percent(12.34, 1), fr.percent(-12.34, 1)]).toEqual(["12.3%", "−12,3\u00a0%"]);
  expect([en.seconds(0.4), fr.seconds(0.4)]).toEqual(["0.4\u00a0s", "0,4\u00a0s"]);
  expect([en.number(1234.5), fr.number(0.12345)]).toEqual(["1230", "0,123"]);
  expect([en.and(["a", "b", "c"]), fr.and(["a", "b", "c"])]).toEqual(["a, b and c", "a, b et c"]);
  expect([en.or(["a", "b"]), fr.or(["a", "b"]), fr.and([])]).toEqual(["a or b", "a ou b", ""]);
  expect([1, 2].map(en.buttons)).toEqual(["1 button", "2 buttons"]);
  // Only its first value: a name can hold what looks like another one.
  expect(fr.sends("{what}", "$&")).toBe("Envoie à {what}\u00a0: $&.");
  await expect(load("xx")).rejects.toThrow();
});

test("the first language that exists is chosen", () => {
  const all = ["en", "fr", "pt-BR", "zh-Hant"];
  expect(pick(["de", "fr-CA", "en"], all)).toBe("fr");
  expect(pick(["pt"], all)).toBe("pt-BR");
  expect(pick(["pt-br"], all)).toBe("pt-BR");
  expect(pick(["de"], all)).toBe("en");
  expect(pick([], all)).toBe("en");
});
