/** The language and the look, and what else each browser keeps. */
import { type Words, languages, load, pick } from "./words";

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

const codes = languages.map(({ code }) => code);

class Preferences {
  #language = $state("en");
  /** From `start`, before the page shows anything. */
  #words = $state.raw<Words>();
  /** The language that could not be loaded. */
  failed = $state<string | null>(null);
  look = $state<Look>("light");
  #wanted = "";

  constructor() {
    const dark = matchMedia("(prefers-color-scheme: dark)").matches;
    this.look = (kept("look") ?? (dark ? "dark" : "light")) === "dark" ? "dark" : "light";
  }

  get language(): string {
    return this.#language;
  }

  get words(): Words {
    if (!this.#words) throw new Error("no language yet");
    return this.#words;
  }

  /** Returns whether the page can speak. */
  start(): Promise<boolean> {
    return this.#load(pick([kept("language") ?? [], navigator.languages].flat(), codes));
  }

  async #load(language: string): Promise<boolean> {
    this.#wanted = language;
    this.failed = null;
    try {
      const words = await load(language);
      // Another one has been chosen in the meantime.
      if (this.#wanted !== language) return false;
      this.#words = words;
      this.#language = language;
      return true;
    } catch {
      if (this.#wanted === language) this.failed = language;
      return false;
    }
  }

  /** The page keeps its language until the other one is there. */
  async speak(language: string): Promise<boolean> {
    const isLoaded = await this.#load(language);
    if (isLoaded) keep("language", language);
    return isLoaded;
  }

  nextLook() {
    this.look = this.look === "dark" ? "light" : "dark";
    keep("look", this.look);
  }
}

export const preferences = new Preferences();
