/** What someone points at or has chosen, and all that is linked to it. */
import { type Studio, chain } from "./studio";

export class Choice {
  chosen = $state<string | null>(null);
  pointed = $state<string | null>(null);
  #studio: () => Studio;
  #touch: () => boolean;
  /** `null` when everything is shown. */
  lit = $derived.by(() => {
    const current = this.pointed ?? this.chosen;
    return current === null ? null : chain(this.#studio(), current);
  });

  /** With `touch`, nothing is only pointed at. */
  constructor(studio: () => Studio, touch: () => boolean) {
    this.#studio = studio;
    this.#touch = touch;
  }

  shows(node: string): boolean {
    return !this.lit || this.lit.has(node);
  }

  /** Whether a box holds something to show. */
  opens(box: string): boolean {
    return this.shows(box) || (this.#studio().boxes.get(box) ?? []).some((node) => this.shows(node));
  }

  clear() {
    this.chosen = null;
    this.pointed = null;
  }

  /** The attributes of a button that chooses `id`. */
  of(id: string) {
    const point = () => {
      if (!this.#touch()) this.pointed = id;
    };
    const leave = () => {
      if (this.pointed === id) this.pointed = null;
    };
    return {
      type: "button" as const,
      "aria-pressed": this.chosen === id,
      onpointerenter: (event: PointerEvent) => {
        if (event.pointerType === "mouse") point();
      },
      onpointerleave: leave,
      onfocus: (event: FocusEvent) => {
        if ((event.target as HTMLElement).matches(":focus-visible")) point();
      },
      onblur: leave,
      onclick: () => {
        this.chosen = this.chosen === id ? null : id;
        this.pointed = null;
      },
    };
  }
}
