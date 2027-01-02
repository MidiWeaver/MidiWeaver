/** The log that someone has opened. It stays when the page changes. */
import type { Desk } from "./desk.svelte";
import { isDevice, isWired } from "./doc";
import { type Block, type Held, type Kind, type Noted, PI, type Wanted, add, hold, isWanted } from "./log";
import { keep, kept } from "./prefs.svelte";

/** In pixels. */
export const LOWEST = 200;
const USUAL = 372;

export class Log {
  #desk: Desk;
  isOpen = $state(false);
  #blocks = $state.raw<readonly Block[]>([]);
  held = $state.raw<Held>({});
  /** What was shown when it was paused. */
  #frozen = $state.raw<readonly Block[] | null>(null);
  /** How many messages came since then. */
  fresh = $state(0);
  /** The devices that are not shown. */
  #off = $state.raw<readonly string[]>([]);
  hidden = $state.raw<readonly Kind[]>([]);
  channel = $state<number | null>(null);
  height = $state(Math.max(Number(kept("log")) || USUAL, LOWEST));
  /** From the time of the lines to that of this browser, in milliseconds. */
  #shift = $state(Number.POSITIVE_INFINITY);
  /** From the time of the engine to that of the lines, in seconds. It changes when
   * the engine starts again. */
  #base = 0;
  #last = 0;

  constructor(desk: Desk) {
    this.#desk = desk;
  }

  /** What the engine runs, and not the draft. */
  #hardware = $derived.by(() => this.#desk.link.config?.files["hardware.toml"]);
  inputs = $derived.by(() => {
    const all = Object.entries(this.#hardware?.inputs ?? {});
    const devices = all.filter(([, input]) => isDevice(input)).map(([name]) => `input ${name}`);
    return all.some(([, input]) => isWired(input)) ? [...devices, PI] : devices;
  });
  outputs = $derived.by(() => Object.keys(this.#hardware?.outputs ?? {}).map((name) => `output ${name}`));
  devices = $derived.by(() => [...this.inputs, ...this.outputs]);
  shown = $derived.by(() => this.devices.filter((device) => !this.#off.includes(device)));
  blocks = $derived.by(() => this.#frozen ?? this.#blocks);
  isPaused = $derived.by(() => this.#frozen !== null);
  wanted = $derived.by((): Wanted => ({
    devices: this.shown,
    hidden: this.hidden,
    channel: this.channel,
  }));
  /** How many filters leave something out. */
  filters = $derived.by(() => this.hidden.length + (this.channel === null ? 0 : 1));
  /** The same as in the other pages. */
  isLocked = $derived.by(() => this.#hardware?.locked ?? false);

  /** For this browser, in milliseconds. */
  timeOf(at: number): number {
    return at * 1000 + this.#shift;
  }

  isAway(device: string): boolean {
    return this.#desk.link.engine?.devices?.[device] === null;
  }

  isAlone(device: string): boolean {
    return this.isOpen && this.devices.length > 1 && this.shown.length === 1 && this.shown[0] === device;
  }

  show(devices: readonly string[]) {
    this.#off = this.devices.filter((device) => !devices.includes(device));
  }

  flip(device: string) {
    const { shown } = this;
    this.show(shown.includes(device) ? shown.filter((each) => each !== device) : [...shown, device]);
  }

  flipKind(kind: Kind) {
    this.hidden = this.hidden.includes(kind)
      ? this.hidden.filter((each) => each !== kind)
      : [...this.hidden, kind];
  }

  /** Opens it on every device, or on one alone. */
  open(device?: string) {
    this.#off = device === undefined ? [] : this.devices.filter((each) => each !== device);
    this.isOpen = true;
  }

  /** What is closed begins again with nothing. */
  close() {
    this.isOpen = false;
    this.clear();
    this.held = {};
    this.#frozen = null;
  }

  clear() {
    this.#blocks = [];
    this.fresh = 0;
    if (this.#frozen) this.#frozen = [];
  }

  pause() {
    this.#frozen = this.#frozen ? null : this.#blocks;
    this.fresh = 0;
  }

  resize(height: number) {
    this.height = Math.round(Math.min(Math.max(height, LOWEST), Math.max(innerHeight - 120, LOWEST)));
    keep("log", `${this.height}`);
  }

  hear(lines: Noted[]) {
    let before = this.#last;
    const at = lines.findLast((line) => line.at !== undefined)?.at;
    if (at !== undefined) {
      const now = Date.now();
      // The engine has started again.
      if (at + this.#base < this.#last) {
        this.#base = (now - this.#shift) / 1000 - at;
        this.held = {};
      }
      this.#last = at + this.#base;
      // The quickest one to come gives the best idea.
      this.#shift = Math.min(this.#shift, now - this.#last * 1000);
    }
    this.held = hold(this.held, lines);
    const timed = lines.map((line) => {
      // What is missing is between two others.
      if (line.at !== undefined) before = line.at + this.#base;
      return { ...line, at: before };
    });
    this.#blocks = add(this.#blocks, timed);
    if (this.isPaused) this.fresh += lines.filter((line) => isWanted(line, this.wanted)).length;
  }
}
