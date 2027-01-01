/** What someone hears of the patch that is tried. */
import { keep, kept } from "./prefs.svelte";
import { type Sound, Synth, isSound } from "./synth";
import { Timeline } from "./timeline";

/** The time in seconds, the output or `null` for a key, and the message. */
export type Played = [at: number, output: string | null, bytes: number[]];
export const HEARINGS = ["before", "after", "both"] as const;
export type Hearing = (typeof HEARINGS)[number];

const SMOOTH = 0.01;
/** In milliseconds. */
const FADE = 300;

interface Side {
  gain: GainNode;
  pan: StereoPannerNode;
  synth: Synth | null;
}

export class Ears {
  /** Some browsers cannot. */
  isPossible = typeof AudioContext === "function";
  isOn = $state(false);
  #hearing = $state<Hearing>("after");
  /** Not too loud in headphones, and never kept. */
  #volume = $state(0.5);
  #sound = $state<Sound>("plain");
  #context: AudioContext | null = null;
  #master: GainNode | null = null;
  #sides: { before: Side; after: Side } | null = null;
  #timeline = new Timeline();

  constructor() {
    const sound = kept("sound");
    if (isSound(sound)) this.#sound = sound;
  }

  /** The instrument, the same before and after the patch. */
  get sound() {
    return this.#sound;
  }

  set sound(sound) {
    this.#sound = sound;
    keep("sound", sound);
    if (!this.#context || !this.#sides) return;
    for (const { synth } of Object.values(this.#sides)) synth?.choose(sound, this.#context.currentTime);
  }

  get hearing() {
    return this.#hearing;
  }

  set hearing(hearing) {
    this.#hearing = hearing;
    this.#mix();
  }

  /** From 0 to 1. */
  get volume() {
    return this.#volume;
  }

  set volume(volume) {
    this.#volume = volume;
    this.#mix();
  }

  /** To be called by a click: a browser refuses any other sound. */
  start() {
    if (!this.#context) {
      const context = new AudioContext({ latencyHint: "interactive" });
      this.#master = new GainNode(context, { gain: 0 });
      // Many notes together do not crackle.
      const limiter = new DynamicsCompressorNode(context, { threshold: -12, ratio: 12, attack: 0.002 });
      limiter.connect(this.#master).connect(context.destination);
      const side = (): Side => {
        const [gain, pan] = [new GainNode(context, { gain: 0 }), new StereoPannerNode(context)];
        gain.connect(pan).connect(limiter);
        return { gain, pan, synth: null };
      };
      this.#sides = { before: side(), after: side() };
      this.#context = context;
    }
    void this.#context.resume();
    this.isOn = true;
    this.#mix();
  }

  stop() {
    this.isOn = false;
    this.silence();
    // Once it has faded out.
    setTimeout(() => {
      if (!this.isOn) void this.#context?.suspend();
    }, FADE);
  }

  #mix() {
    if (!this.#context || !this.#sides || !this.#master) return;
    const now = this.#context.currentTime;
    const hearing = this.#hearing;
    this.#master.gain.setTargetAtTime(this.#volume ** 2 * 2, now, SMOOTH);
    for (const [name, place] of [["before", -1], ["after", 1]] as const) {
      const { gain, pan } = this.#sides[name];
      gain.gain.setTargetAtTime(hearing === "both" || hearing === name ? 1 : 0, now, SMOOTH);
      pan.pan.setTargetAtTime(hearing === "both" ? place : 0, now, SMOOTH);
    }
  }

  silence() {
    if (!this.#context || !this.#sides) return;
    for (const side of Object.values(this.#sides)) {
      side.synth?.close(this.#context.currentTime);
      side.synth = null;
    }
  }

  /** The trial begins again. `isHeld` to hear a note without any key. */
  begin(isHeld: boolean) {
    this.silence();
    if (!this.isOn || !this.#context || !this.#sides) return;
    this.#timeline = new Timeline();
    for (const side of Object.values(this.#sides)) {
      side.synth = new Synth(this.#context, side.gain, this.#sound);
      if (isHeld) side.synth.hold(this.#context.currentTime);
    }
  }

  hear(played: Played[]) {
    if (!this.isOn || !this.#context || !this.#sides) return;
    for (const [at, output, bytes] of played) {
      const time = this.#timeline.place(at, this.#context.currentTime);
      const { synth } = output === null ? this.#sides.before : this.#sides.after;
      synth?.play(bytes, time);
    }
  }
}
