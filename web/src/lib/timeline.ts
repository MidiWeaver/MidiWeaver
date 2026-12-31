/** When to play what the Pi has played. */

/** In seconds. What comes later than the others within this time is awaited. */
const LEAST = 0.03;
const MOST = 0.15;
const SPARE = 0.01;
/** The clocks of the Pi and of the sound drift apart. */
const MEMORY = 10;

/** The network brings the notes with an uneven delay. They all wait for the
 * slowest of the last ones, so that the rhythm is that of the Pi. */
export class Timeline {
  #leads: { now: number; lead: number }[] = [];
  #last = 0;

  /** `at` is the time on the Pi, and `now` that of the sound. */
  place(at: number, now: number): number {
    this.#leads = this.#leads.filter((each) => now - each.now < MEMORY);
    this.#leads.push({ now, lead: now - at });
    const leads = this.#leads.map(({ lead }) => lead);
    const first = Math.min(...leads);
    const wait = Math.min(Math.max(Math.max(...leads) - first + SPARE, LEAST), MOST);
    // Never before the previous one: a note does not end before it begins.
    this.#last = Math.max(at + first + wait, now, this.#last);
    return this.#last;
  }
}
