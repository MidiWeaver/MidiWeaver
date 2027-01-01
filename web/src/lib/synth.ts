/** A small synthesizer, to hear a patch without any device. It only uses what a
 * browser gives to a page without HTTPS: no audio worklet. */

interface Timbre {
  wave: OscillatorType;
  /** The second oscillator, in cents. */
  detune: number;
  /** In seconds. */
  attack: number;
  decay: number;
  /** What is left of the level while the key is held. */
  sustain: number;
  release: number;
}

const DEFAULT: Timbre = { wave: "sawtooth", detune: 7, attack: 0.004, decay: 0.3, sustain: 0.6, release: 0.12 };
/** For a note that goes on without any key. */
const steady = (timbre: Timbre): Timbre => ({ ...timbre, attack: 0.05, sustain: 1 });
/** One for each family of eight programs of General MIDI, in their order: they
 * only have to sound different. */
const FAMILIES = {
  piano: { wave: "triangle", detune: 3, attack: 0.002, decay: 1.2, sustain: 0.1, release: 0.2 },
  bells: { wave: "sine", detune: 1200, attack: 0.001, decay: 0.6, sustain: 0, release: 0.4 },
  organ: { wave: "sine", detune: 1200, attack: 0.008, decay: 0.1, sustain: 0.9, release: 0.05 },
  guitar: { wave: "sawtooth", detune: 0, attack: 0.002, decay: 0.7, sustain: 0.05, release: 0.15 },
  bass: { wave: "square", detune: -1200, attack: 0.003, decay: 0.5, sustain: 0.4, release: 0.08 },
  strings: { wave: "sawtooth", detune: 12, attack: 0.15, decay: 0.3, sustain: 0.8, release: 0.35 },
  ensemble: { wave: "triangle", detune: 14, attack: 0.2, decay: 0.3, sustain: 0.9, release: 0.4 },
  brass: { wave: "sawtooth", detune: 4, attack: 0.04, decay: 0.2, sustain: 0.75, release: 0.1 },
  reed: { wave: "square", detune: 0, attack: 0.03, decay: 0.1, sustain: 0.85, release: 0.08 },
  flute: { wave: "sine", detune: 5, attack: 0.05, decay: 0.1, sustain: 0.9, release: 0.12 },
  lead: { wave: "square", detune: 9, attack: 0.003, decay: 0.2, sustain: 0.8, release: 0.08 },
  pad: { wave: "triangle", detune: 18, attack: 0.5, decay: 0.5, sustain: 0.9, release: 0.9 },
  effects: { wave: "sawtooth", detune: 702, attack: 0.3, decay: 0.8, sustain: 0.5, release: 0.8 },
  world: { wave: "triangle", detune: 1205, attack: 0.002, decay: 0.8, sustain: 0.1, release: 0.2 },
  percussion: { wave: "sine", detune: 2786, attack: 0.001, decay: 0.35, sustain: 0, release: 0.2 },
  noises: { wave: "square", detune: 611, attack: 0.05, decay: 1, sustain: 0.3, release: 0.4 },
} satisfies Record<string, Timbre>;
const BY_PROGRAM: Timbre[] = Object.values(FAMILIES);

/** What someone can choose. `plain` is what a device plays before any program. */
export const SOUNDS = [
  "plain",
  ...(Object.keys(FAMILIES) as (keyof typeof FAMILIES)[]),
  "drums",
] as const;
export type Sound = (typeof SOUNDS)[number];
export const isSound = (name: string | null): name is Sound =>
  (SOUNDS as readonly (string | null)[]).includes(name);
const timbreOf = (sound: Sound): Timbre =>
  sound === "plain" || sound === "drums" ? DEFAULT : FAMILIES[sound];

/** The CCs at rest, and those that a device does not usually receive. */
const REST: Record<number, number> = { 1: 0, 7: 100, 10: 64, 11: 127, 64: 0, 71: 20, 74: 90 };
const DRUMS = 10;
/** How fast a control moves, without a click. */
const SMOOTH = 0.008;
/** In cents, for the whole travel. */
const BEND = 200;
const VIBRATO = 60;
const PRESSURE = 2400;
const VOICES = 32;
/** The note that is held for a patch that receives none. */
export const HELD_NOTE = 48;

const square = (value: number) => (value / 127) ** 2;
const pitch = (note: number) => 440 * 2 ** ((note - 69) / 12);

class Voice {
  note: number;
  velocity: number;
  isSteady: boolean;
  /** The key is down. */
  held = true;
  #gain: GainNode;
  #press: GainNode;
  #sources: OscillatorNode[];
  #timbre: Timbre;
  over = false;

  constructor(channel: Channel, note: number, velocity: number, isSteady: boolean, time: number) {
    const timbre = isSteady ? steady(channel.timbre) : channel.timbre;
    const { context } = channel;
    this.note = note;
    this.velocity = velocity;
    this.isSteady = isSteady;
    this.#timbre = timbre;
    this.#gain = new GainNode(context, { gain: 0 });
    this.#press = new GainNode(context);
    this.#gain.connect(this.#press).connect(channel.filter);
    const level = 0.05 + 0.4 * square(velocity);
    this.#gain.gain.setTargetAtTime(level, time, timbre.attack / 3);
    this.#gain.gain.setTargetAtTime(level * timbre.sustain, time + timbre.attack, timbre.decay / 3);
    // Softer, so that the two never cancel each other.
    const second = new GainNode(context, { gain: 0.3 });
    second.connect(this.#gain);
    this.#sources = [0, timbre.detune].map((detune, place) => {
      const source = new OscillatorNode(context, { type: timbre.wave, frequency: pitch(note), detune });
      channel.bend.connect(source.detune);
      source.connect(place ? second : this.#gain);
      source.start(time);
      source.onended = () => {
        source.disconnect();
        channel.bend.disconnect(source.detune);
        this.#press.disconnect();
      };
      return source;
    });
  }

  press(value: number, time: number) {
    this.#press.gain.setTargetAtTime(1 + value / 127, time, SMOOTH);
  }

  release(time: number, release = this.#timbre.release) {
    if (this.over) return;
    this.over = true;
    this.#gain.gain.cancelScheduledValues(time);
    this.#gain.gain.setTargetAtTime(0, time, release / 3);
    for (const source of this.#sources) source.stop(time + release * 3);
  }
}

class Channel {
  context: BaseAudioContext;
  filter: BiquadFilterNode;
  /** In cents, for all the voices. */
  bend: ConstantSourceNode;
  #wheel: GainNode;
  #vibrato: OscillatorNode;
  #level: GainNode;
  #pan: StereoPannerNode;
  #controls = new Map<number, number>();
  timbre: Timbre;
  #sound: Sound;
  /** It decides, rather than what someone has chosen. */
  #hasProgram = false;
  #voices: Voice[] = [];

  constructor(context: BaseAudioContext, out: AudioNode, sound: Sound, time: number) {
    this.context = context;
    this.#sound = sound;
    this.timbre = timbreOf(sound);
    this.filter = new BiquadFilterNode(context, { type: "lowpass" });
    this.#level = new GainNode(context);
    this.#pan = new StereoPannerNode(context);
    this.filter.connect(this.#level).connect(this.#pan).connect(out);
    this.bend = new ConstantSourceNode(context, { offset: 0 });
    this.#vibrato = new OscillatorNode(context, { frequency: 5.5 });
    this.#wheel = new GainNode(context, { gain: 0 });
    this.#vibrato.connect(this.#wheel).connect(this.bend.offset);
    this.bend.start();
    this.#vibrato.start();
    for (const cc of [7, 10, 71, 74]) this.#apply(cc, time, true);
  }

  #at = (cc: number): number => this.#controls.get(cc) ?? REST[cc] ?? 0;

  #apply(cc: number, time: number, isFirst = false) {
    const value = this.#at(cc);
    const set = (param: AudioParam, to: number) => {
      if (isFirst) param.value = to;
      else param.setTargetAtTime(to, time, SMOOTH);
    };
    switch (cc) {
      case 1:
        return set(this.#wheel.gain, (value / 127) * VIBRATO);
      case 7:
      case 11:
        return set(this.#level.gain, square(this.#at(7)) * square(this.#at(11)));
      case 10:
        return set(this.#pan.pan, Math.max(-1, (value - 64) / 63));
      case 71:
        return set(this.filter.Q, (value / 127) * 20);
      case 74:
        // From 100 Hz to 16 kHz.
        return set(this.filter.frequency, 100 * 160 ** (value / 127));
      case 64:
        if (value < 64) this.#let(time);
    }
  }

  /** Lets go the notes that only the pedal holds. */
  #let(time: number) {
    for (const voice of this.#voices) if (!voice.held) voice.release(time);
    this.#voices = this.#voices.filter(({ over }) => !over);
  }

  on(note: number, velocity: number, time: number, isSteady = false) {
    for (const voice of this.#voices) if (voice.note === note) voice.release(time, 0.02);
    this.#voices = this.#voices.filter(({ over }) => !over);
    if (this.#voices.length >= VOICES) this.#voices.shift()?.release(time, 0.02);
    this.#voices.push(new Voice(this, note, velocity, isSteady, time));
  }

  off(note: number, time: number) {
    for (const voice of this.#voices) if (voice.note === note) voice.held = false;
    if (this.#at(64) < 64) this.#let(time);
  }

  control(cc: number, value: number, time: number) {
    if (cc === 120 || cc === 123) {
      for (const voice of this.#voices) {
        voice.held = false;
        if (cc === 120) voice.release(time, 0.02);
      }
      if (cc === 120 || this.#at(64) < 64) this.#let(time);
    } else if (cc === 121) {
      for (const each of [1, 11, 64]) this.control(each, REST[each] ?? 0, time);
      this.pitch(0, time);
      this.pressure(0, time);
    } else if (REST[cc] !== undefined) {
      this.#controls.set(cc, value);
      this.#apply(cc, time);
    }
  }

  program(number: number) {
    this.timbre = BY_PROGRAM[number >> 3] ?? DEFAULT;
    this.#hasProgram = true;
  }

  get isDrums(): boolean {
    return this.#sound === "drums" && !this.#hasProgram;
  }

  /** What is held is played again, to compare. */
  choose(sound: Sound, time: number) {
    this.#sound = sound;
    if (this.#hasProgram) return;
    this.timbre = timbreOf(sound);
    const voices = this.#voices;
    this.#voices = [];
    for (const voice of voices) {
      voice.release(time, 0.02);
      const { note, velocity, isSteady } = voice;
      if (voice.held && (isSteady || !this.isDrums)) this.on(note, velocity, time, isSteady);
    }
  }

  /** From -8192 to 8191. */
  pitch(value: number, time: number) {
    this.bend.offset.setTargetAtTime((value / 8192) * BEND, time, SMOOTH);
  }

  pressure(value: number, time: number) {
    this.filter.detune.setTargetAtTime((value / 127) * PRESSURE, time, SMOOTH);
  }

  touch(note: number, value: number, time: number) {
    for (const voice of this.#voices) if (voice.note === note) voice.press(value, time);
  }

  /** Where the drums go: they have no key to release. */
  get drums(): AudioNode {
    return this.#level;
  }

  close(time: number) {
    for (const voice of this.#voices) voice.release(time, 0.03);
    this.bend.stop(time + 0.2);
    this.#vibrato.stop(time + 0.2);
    this.bend.onended = () => this.#pan.disconnect();
  }
}

interface Drum {
  /** Of the skin, at the hit, then after `fall` seconds. */
  tone?: [number, number];
  fall?: number;
  /** Lets the noise above this frequency through. */
  noise?: number;
  /** In seconds. */
  length: number;
  level: number;
}

const KICK: Drum = { tone: [140, 45], fall: 0.06, length: 0.35, level: 0.9 };
const SNARE: Drum = { tone: [220, 170], fall: 0.04, noise: 1500, length: 0.2, level: 0.5 };
const RIM: Drum = { tone: [900, 700], fall: 0.01, noise: 3000, length: 0.05, level: 0.4 };
const CLAP: Drum = { noise: 1100, length: 0.16, level: 0.5 };
const HAT: Drum = { noise: 7500, length: 0.05, level: 0.35 };
const OPEN: Drum = { noise: 7000, length: 0.4, level: 0.3 };
const CYMBAL: Drum = { noise: 5000, length: 1.2, level: 0.3 };

export function drumOf(note: number): Drum {
  if (note === 35 || note === 36) return KICK;
  if (note === 38 || note === 40) return SNARE;
  if (note === 39) return CLAP;
  if (note === 42 || note === 44) return HAT;
  if (note === 46) return OPEN;
  if ([49, 51, 52, 53, 55, 57, 59].includes(note)) return CYMBAL;
  if (note >= 41 && note <= 50) {
    const high = 80 * 2 ** ((note - 41) / 9);
    return { tone: [high * 1.6, high], fall: 0.05, length: 0.3, level: 0.7 };
  }
  return RIM;
}

/** Brings a key among those that have a drum, by octaves. */
const drumKey = (note: number) => (note >= 35 && note < 60 ? note : 36 + ((note + 12) % 24));

export class Synth {
  #context: BaseAudioContext;
  #out: GainNode;
  #sound: Sound;
  #channels = new Map<number, Channel>();
  #noise: AudioBuffer | null = null;
  /** The channel of the note that is held, if any. */
  #held: number | null = null;

  constructor(context: BaseAudioContext, out: AudioNode, sound: Sound = "plain") {
    this.#context = context;
    this.#sound = sound;
    this.#out = new GainNode(context);
    this.#out.connect(out);
  }

  #channel(number: number, time: number): Channel {
    let channel = this.#channels.get(number);
    if (!channel) {
      channel = new Channel(this.#context, this.#out, this.#sound, time);
      this.#channels.set(number, channel);
    }
    return channel;
  }

  /** For every channel that has not received a program. */
  choose(sound: Sound, time: number) {
    this.#sound = sound;
    for (const channel of this.#channels.values()) channel.choose(sound, time);
  }

  /** Holds a note, on the channel of what comes next: it follows its CCs. */
  hold(time: number, channel = 1) {
    if (this.#held === channel) return;
    if (this.#held !== null) this.#channel(this.#held, time).off(HELD_NOTE, time);
    this.#held = channel;
    this.#channel(channel, time).on(HELD_NOTE, 90, time, true);
  }

  /** Plays a MIDI message at `time`, which is not before the previous one. */
  play([status = 0, data = 0, more = 0]: number[], time: number) {
    const number = (status & 15) + 1;
    const channel = this.#channel(number, time);
    if (this.#held !== null && number !== DRUMS) this.hold(time, number);
    switch (status & 0xf0) {
      case 0x90:
        if (!more) return channel.off(data, time);
        if (number === DRUMS) return this.#hit(channel, drumOf(data), more, time);
        if (channel.isDrums) return this.#hit(channel, drumOf(drumKey(data)), more, time);
        return channel.on(data, more, time);
      case 0x80:
        return channel.off(data, time);
      case 0xa0:
        return channel.touch(data, more, time);
      case 0xb0:
        return channel.control(data, more, time);
      case 0xc0:
        return channel.program(data);
      case 0xd0:
        return channel.pressure(data, time);
      case 0xe0:
        return channel.pitch(data + more * 128 - 8192, time);
    }
  }

  #hit(channel: Channel, { tone, fall = 0, noise, length, level }: Drum, velocity: number, time: number) {
    const context = this.#context;
    const gain = new GainNode(context, { gain: 0 });
    gain.gain.setValueAtTime(level * (0.1 + 0.9 * square(velocity)), time);
    gain.gain.setTargetAtTime(0, time + 0.005, length / 4);
    gain.connect(channel.drums);
    const sources: AudioScheduledSourceNode[] = [];
    if (tone) {
      const source = new OscillatorNode(context, { frequency: tone[0] });
      source.frequency.setValueAtTime(tone[0], time);
      source.frequency.exponentialRampToValueAtTime(tone[1], time + fall);
      source.connect(gain);
      sources.push(source);
    }
    if (noise) {
      const source = new AudioBufferSourceNode(context, { buffer: this.#hiss(), loop: true });
      source.connect(new BiquadFilterNode(context, { type: "highpass", frequency: noise })).connect(gain);
      sources.push(source);
    }
    for (const source of sources) {
      source.start(time);
      source.stop(time + length * 2);
      source.onended = () => gain.disconnect();
    }
  }

  #hiss(): AudioBuffer {
    if (!this.#noise) {
      const { sampleRate } = this.#context;
      this.#noise = new AudioBuffer({ length: sampleRate, sampleRate });
      const data = this.#noise.getChannelData(0);
      for (let place = 0; place < data.length; place++) data[place] = Math.random() * 2 - 1;
    }
    return this.#noise;
  }

  /** Fades out, for good. */
  close(time: number) {
    this.#out.gain.setTargetAtTime(0, time, 0.01);
    for (const channel of this.#channels.values()) channel.close(time);
  }
}
