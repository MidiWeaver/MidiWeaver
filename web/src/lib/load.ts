/** How busy the processor and the outputs are, in words. */
import type { Load, Traffic } from "./config";
import type { Words } from "./words";

/** Below this, in seconds, nobody hears it. */
const LATE = 0.05;

export interface Part {
  name: string;
  color: string;
  share: number;
  text: string;
  more: string;
}

export interface Busy {
  name: string;
  late: boolean;
  text: string;
  /** `null` when nobody knows how much the device can take. */
  share: number | null;
}

export function processor(load: Load, w: Words): { total: string; parts: Part[] } | null {
  const { cpu } = load;
  if (!cpu) return null;
  const total = (cpu.engine ?? 0) + cpu.web + cpu.system;
  const part = (name: string, color: string, share: number, more = "") => ({
    name,
    color,
    share,
    text: w.percent(share, 1),
    more,
  });
  const engine = cpu.engine ?? 0;
  const ofCore = w.ofCore(w.percent(engine * cpu.cores, engine * cpu.cores < 10 ? 1 : 0));
  return {
    total: w.percent(total),
    parts: [
      ...(cpu.engine === null ? [] : [part(w.engine, "var(--on-bar)", engine, ofCore)]),
      part(w.interface, "var(--load-2)", cpu.web),
      part(w.system, "var(--load-3)", cpu.system),
    ],
  };
}

export function busy(name: string, traffic: Traffic, w: Words): Busy {
  const late = traffic.late ?? 0;
  if (traffic.late === null) {
    return { name, late: false, text: w.perSecond(traffic.rate ?? 0), share: null };
  }
  const text = late > LATE ? w.late(w.seconds(Math.max(late, 0.1))) : w.onTime;
  return { name, late: late > LATE, text, share: Math.min((traffic.cable ?? 0) * 100, 100) };
}

/** The one to look at first: the latest, then the busiest cable. */
export function worst(load: Load, w: Words): Busy | null {
  const outputs = Object.entries(load.outputs ?? {});
  outputs.sort(
    ([, a], [, b]) =>
      (b.late ?? -1) - (a.late ?? -1) ||
      (b.cable ?? -1) - (a.cable ?? -1) ||
      (b.rate ?? 0) - (a.rate ?? 0),
  );
  const [first] = outputs;
  return first ? busy(first[0], first[1], w) : null;
}
