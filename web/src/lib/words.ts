/** Everything that the page says, in the language that it has loaded. */
import type en from "../languages/en.json";
import { SLOTS } from "./slots";

type Texts = Omit<typeof en, "language">;
type Args<Names extends readonly string[]> = {
  -readonly [Place in keyof Names]: Names[Place] extends "count" ? number : string | number;
};
/** Groups where the page looks for any word of a configuration. */
type Open =
  | "systemPatches"
  | "hits"
  | "words"
  | "settings"
  | "ofNode"
  | "scales"
  | "chords"
  | "ccs";
/** A name and what it means. */
type Pair = [string, string];
/** The texts to complete become functions. */
type Filled<Text, Slots> = {
  [Key in keyof Text]: Key extends keyof Slots
    ? Slots[Key] extends readonly string[]
      ? (...values: Args<Slots[Key]>) => string
      : Filled<Text[Key], Slots[Key]>
    : Text[Key] extends string[]
      ? Pair
      : Text[Key] extends object
        ? Key extends Open
          ? Record<string, Text[Key][keyof Text[Key]] extends string[] ? Pair : string>
          : Filled<Text[Key], object>
        : Text[Key];
};

export type Words = Filled<Texts, typeof SLOTS> & ReturnType<typeof signs>;

/** Written by `vite.config.ts`, from the files. */
declare const LANGUAGES: readonly { code: string; name: string }[];
export const languages = LANGUAGES;

const FILES = import.meta.glob<Texts>("../languages/*.json", { import: "default" });

/** Numbers and lists, which each browser knows how to write. */
function signs(language: string) {
  // No comma before the last "and".
  const locale = language === "en" ? "en-GB" : language;
  const write = (value: number, options: Intl.NumberFormatOptions) =>
    new Intl.NumberFormat(locale, { useGrouping: false, ...options })
      .format(value)
      .replace("-", "−")
      .replace("\u202f", "\u00a0");
  const fixed = (digits: number) => ({ minimumFractionDigits: digits, maximumFractionDigits: digits });
  const list = (type: "conjunction" | "disjunction") => {
    const format = new Intl.ListFormat(locale, { type });
    return (items: string[]) => format.format(items);
  };
  const clock = new Intl.DateTimeFormat(locale, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    fractionalSecondDigits: 3,
    hourCycle: "h23",
  });
  return {
    /** With three digits. */
    number: (value: number) => write(value, { maximumSignificantDigits: 3 }),
    percent: (share: number, digits = 0) =>
      write(share / 100, { style: "percent", ...fixed(digits) }),
    /** Of a day, to the millisecond. */
    clock: (time: number) => clock.format(time),
    seconds: (time: number) => `${write(time, fixed(1))}\u00a0s`,
    and: list("conjunction"),
    or: list("disjunction"),
  };
}

type Plural = Partial<Record<Intl.LDMLPluralRule, string>>;

/** Makes functions of the texts to complete. */
function fill(texts: object, slots: object, plural: Intl.PluralRules): object {
  const filled = Object.entries(texts).map(([key, text]: [string, string | Plural]) => {
    const names = (slots as Record<string, object | undefined>)[key];
    if (!names) return [key, text];
    if (!Array.isArray(names)) return [key, fill(text as object, names, plural)];
    return [
      key,
      (...values: (string | number)[]) => {
        const count = Number(values[names.indexOf("count")]);
        const chosen = typeof text === "string" ? text : (text[plural.select(count)] ?? text.other ?? "");
        return chosen.replace(/\{(\w+)\}/g, (_, name) => String(values[names.indexOf(name)]));
      },
    ];
  });
  return Object.fromEntries(filled);
}

/** Only this language comes from the Pi. */
export async function load(language: string): Promise<Words> {
  const texts = await FILES[`../languages/${language}.json`]?.();
  if (!texts) throw new Error(`no language ${language}`);
  return { ...fill(texts, SLOTS, new Intl.PluralRules(language)), ...signs(language) } as Words;
}

/** The first one that exists, among those that someone reads: `pt` also reads `pt-BR`. */
export function pick(wanted: readonly string[], codes: readonly string[]): string {
  const base = (code: string) => code.toLowerCase().split("-")[0];
  for (const each of wanted) {
    const found =
      codes.find((code) => code.toLowerCase() === each.toLowerCase()) ??
      codes.find((code) => code.toLowerCase() === base(each)) ??
      codes.find((code) => base(code) === base(each));
    if (found) return found;
  }
  return "en";
}
