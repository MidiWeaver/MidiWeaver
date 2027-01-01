/** The language and the look, and what else each browser keeps. */
import { type Language, WORDS } from "./words";

type Look = "light" | "dark";

/** A browser can refuse to keep anything. */
export function kept(name: string): string | null {
  try {
    return localStorage.getItem(name);
  } catch {
    return null;
  }
}

export function keep(name: string, value: string) {
  try {
    localStorage.setItem(name, value);
  } catch {
    // Until the page is closed, then.
  }
}

class Preferences {
  language = $state<Language>("en");
  look = $state<Look>("light");
  words = $derived(WORDS[this.language]);

  constructor() {
    const language = kept("language") ?? navigator.language.slice(0, 2);
    this.language = language === "fr" ? "fr" : "en";
    const dark = matchMedia("(prefers-color-scheme: dark)").matches;
    this.look = (kept("look") ?? (dark ? "dark" : "light")) === "dark" ? "dark" : "light";
  }

  nextLanguage() {
    this.language = this.language === "fr" ? "en" : "fr";
    keep("language", this.language);
  }

  nextLook() {
    this.look = this.look === "dark" ? "light" : "dark";
    keep("look", this.look);
  }
}

export const preferences = new Preferences();
