/** What someone points at or has chosen, and all that is linked to it. While a
 * link is being made, only where it can go. */
import { type Studio, chain } from "./studio";

/** That of a plug, even if nothing is linked to it. */
const boxOf = (id: string) => (id.startsWith("p:") ? `m:${id.slice(2).split("|")[0]}` : id);

interface Aims {
  all: Map<string, { go: () => void }>;
  /** Where the link comes from. */
  from: string;
}

export class Choice {
  chosen = $state<string | null>(null);
  pointed = $state<string | null>(null);
  #studio: () => Studio | null;
  #touch: () => boolean;
  #aims: () => Aims | null;
  #before: () => void;
  /** `null` when everything is shown. */
  lit = $derived.by(() => {
    const aims = this.#aims();
    if (aims) return new Set([...aims.all.keys(), aims.from].flatMap((id) => [id, boxOf(id)]));
    const current = this.pointed ?? this.chosen;
    const studio = this.#studio();
    return current === null || !studio ? null : chain(studio, current);
  });

  /** With `touch`, nothing is only pointed at. `before` is called before each
   * choice. */
  constructor(
    studio: () => Studio | null,
    touch: () => boolean,
    aims: () => Aims | null,
    before: () => void,
  ) {
    this.#before = before;
    this.#studio = studio;
    this.#touch = touch;
    this.#aims = aims;
  }

  shows(node: string): boolean {
    return !this.lit || this.lit.has(node);
  }

  /** Whether a box holds something to show. */
  opens(box: string): boolean {
    return this.shows(box) || (this.#studio()?.boxes.get(box) ?? []).some((node) => this.shows(node));
  }

  choose(id: string) {
    this.chosen = id;
    this.pointed = null;
  }

  clear() {
    this.chosen = null;
    this.pointed = null;
  }

  /** The attributes of a button that chooses `id`. */
  of(id: string) {
    const point = () => {
      if (!this.#touch() && !this.#aims()) this.pointed = id;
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
        const aims = this.#aims();
        if (aims) return aims.all.get(id)?.go();
        this.#before();
        this.chosen = this.chosen === id ? null : id;
        this.pointed = null;
      },
    };
  }
}
