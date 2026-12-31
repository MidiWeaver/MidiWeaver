/** The tempo of the setup. */
import { type PatchFile, type Setup, list } from "./config";
import { type Doc, pathOf, routesOf } from "./doc";
import { parseTime, seconds } from "./settings";

export const SLOWEST = 20;
export const FASTEST = 300;
export const USUAL = 120;

/** Any duration can be a tempo. */
export function bpmOf(text: unknown): number {
  const time = parseTime(text);
  if (!time || time.unit === "note") return USUAL;
  if (time.unit === "bpm") return Number(time.value);
  return Number((60 / seconds(time)).toFixed(2));
}
export const isTempo = (bpm: number) => bpm >= SLOWEST && bpm <= FASTEST;
export const tempoText = (bpm: number) => `${Number(bpm.toFixed(2))}bpm`;

/** What gives the tempo. */
export const MODES = ["none", "fixed", "knob", "device"] as const;
export type Mode = (typeof MODES)[number];

export function modeOf({ clock }: Setup): Mode {
  if (!clock) return "none";
  if (clock.from !== undefined) return "device";
  return typeof clock.tempo === "object" ? "knob" : "fixed";
}

/** The tempo until something else gives it. */
export function restingTempo({ clock }: Setup): number {
  return bpmOf(typeof clock?.tempo === "object" ? clock.tempo.default : clock?.tempo);
}

/** `from` is the knob or the device. */
export function setMode(doc: Doc, mode: Mode, from = "") {
  const setup = doc["setup.toml"];
  if (mode === "none") return void delete setup.clock;
  const rest = tempoText(restingTempo(setup));
  const { to, play } = setup.clock ?? {};
  const knob = { from, out: ["60bpm", "180bpm"] as [string, string], default: rest };
  setup.clock = {
    tempo: mode === "knob" ? knob : rest,
    ...(mode === "device" ? { from } : {}),
    ...(to === undefined ? {} : { to }),
    // The device also starts and stops the others.
    ...(play === undefined || mode === "device" ? {} : { play }),
  };
}

export function setFollowers(doc: Doc, outputs: string[]) {
  const { clock } = doc["setup.toml"];
  if (!clock) return;
  const [only] = outputs;
  if (only === undefined) delete clock.to;
  else clock.to = outputs.length > 1 ? outputs : only;
}
export const followers = (setup: Setup) => list(setup.clock?.to);

const isBeat = (value: unknown): boolean =>
  Array.isArray(value) ? value.some(isBeat) : parseTime(value)?.unit === "note";
const hasBeat = (file: PatchFile | undefined) =>
  (file?.flows ?? []).some(({ through = [] }) =>
    through.some((node) => Object.values(node).some(isBeat)),
  ) || Object.values(file?.params ?? {}).some((param) => isBeat(param.default) || isBeat(param.options));

/** The patches of the routes that count in beats: they need a tempo. */
export function countingPatches(doc: Doc): string[] {
  const routes = routesOf(doc["setup.toml"]).flatMap(({ routes }) => routes);
  const found = routes.filter(
    ({ use = "thru", params = {} }) =>
      hasBeat(doc[pathOf(use)]) || Object.values(params).some(isBeat),
  );
  return [...new Set(found.map(({ use = "thru" }) => use))];
}

/** The tempo of someone who taps it: times in milliseconds, from the first
 * one. `null` until there are enough. */
export function tapped(times: number[]): number | null {
  const [first] = times;
  const last = times.at(-1);
  if (first === undefined || last === undefined || times.length < 3) return null;
  const bpm = Math.round((60_000 * (times.length - 1)) / (last - first));
  return Math.min(FASTEST, Math.max(SLOWEST, bpm));
}
