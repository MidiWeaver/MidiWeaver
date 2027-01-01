/** Checks the files of `src/languages`, and completes them for the page. */
import { readFileSync, readdirSync } from "node:fs";

export interface Texts {
  [key: string]: string | string[] | Texts;
}

const FOLDER = new URL("src/languages/", import.meta.url);
const PLURALS = ["zero", "one", "two", "few", "many", "other"];

export const codes = () =>
  readdirSync(FOLDER)
    .filter((file) => file.endsWith(".json"))
    .map((file) => file.slice(0, -".json".length));
export const read = (code: string): Texts =>
  JSON.parse(readFileSync(new URL(`${code}.json`, FOLDER), "utf8"));

const isPlural = (text: Texts[string] | undefined): text is Record<string, string> =>
  typeof text === "object" && "other" in text && Object.keys(text).every((key) => PLURALS.includes(key));
const isGroup = (text: Texts[string] | undefined): text is Texts =>
  typeof text === "object" && !Array.isArray(text) && !isPlural(text);

/** What is not translated stays in English. */
export function complete(english: Texts, texts: Texts): Texts {
  const all = Object.entries(english).map(([key, text]) => {
    const own = texts[key];
    return [key, isGroup(text) ? complete(text, isGroup(own) ? own : {}) : (own ?? text)];
  });
  return Object.fromEntries(all);
}

/** Without `{count}`: "a route" is as good as "1 route". */
const slotsOf = (text: string) =>
  [...text.matchAll(/\{([^}]*)\}/g)].map(([, name]) => name).filter((name) => name !== "count").toSorted();

/** What is wrong, then what is not translated yet. */
export function check(code: string, english: Texts, texts: Texts, path = ""): { wrong: string[]; missing: string[] } {
  const wrong: string[] = [];
  const missing: string[] = [];
  for (const key of Object.keys(texts)) {
    if (!(key in english)) wrong.push(`${path}${key} is not a text of the page`);
  }
  for (const [key, text] of Object.entries(english)) {
    const own = texts[key];
    const name = path + key;
    if (own === undefined && !isGroup(text)) {
      missing.push(name);
    } else if (isGroup(text)) {
      if (own === undefined || isGroup(own)) {
        const inside = check(code, text, own ?? {}, `${name}.`);
        wrong.push(...inside.wrong);
        missing.push(...inside.missing);
      } else wrong.push(`${name} must be a group of texts`);
    } else if (Array.isArray(text)) {
      if (!Array.isArray(own) || own.length !== text.length || own.some((each) => typeof each !== "string")) {
        wrong.push(`${name} must be a list of ${text.length} texts`);
      }
    } else {
      const source = isPlural(text) ? Object.values(text).join(" ") : (text as string);
      const counts = source.includes("{count}") || isPlural(text);
      if (typeof own !== "string" && !(counts && isPlural(own))) {
        wrong.push(`${name} must be ${counts ? 'a text, or its plurals with "other"' : "a text"}`);
        continue;
      }
      if (typeof own !== "string") {
        const { pluralCategories } = new Intl.PluralRules(code).resolvedOptions();
        for (const form of Object.keys(own)) {
          if (!pluralCategories.includes(form as Intl.LDMLPluralRule)) {
            wrong.push(`${name}: this language has no plural "${form}", only ${pluralCategories.join(", ")}`);
          }
        }
      }
      const expected = new Set(slotsOf(source));
      for (const each of typeof own === "string" ? [own] : Object.values(own)) {
        const found = new Set(slotsOf(each));
        for (const slot of expected) if (!found.has(slot)) wrong.push(`${name} must contain {${slot}}`);
        for (const slot of found) if (!expected.has(slot)) wrong.push(`${name} cannot contain {${slot}}`);
        if (!counts && each.includes("{count}")) wrong.push(`${name} cannot contain {count}`);
      }
    }
  }
  return { wrong, missing };
}
