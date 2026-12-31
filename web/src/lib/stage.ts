/** What is shown on stage. */
import { modeOf, restingTempo } from "./clock";
import type { Config, Engine, Live, Load } from "./config";
import { type Busy, busy } from "./load";
import { launchOf } from "./scenes";
import type { Words } from "./words";

/** The scenes that the engine can start, or those of the files until it runs. */
export const scenesOf = (engine: Engine | null, config: Config | null): string[] =>
  engine?.scenes ?? Object.keys(config?.files["setup.toml"].scenes ?? {});

/** The control that starts a scene. For a selector, with its positions. */
export function starter(config: Config | null, scene: string): string {
  if (!config) return "";
  const launch = launchOf(config.files["setup.toml"]);
  if (!launch.one) return launch.of[scene] ?? "";
  const places = launch.scenes.flatMap((name, place) => (name === scene ? [place] : []));
  return launch.from && places.length ? `${launch.from} ${places.join(", ")}` : "";
}

/** In beats per minute. That of a device or of a knob is never quite the same. */
export function tempoOf(config: Config | null, live: Live | null): number | null {
  const tempo = live?.tempo ?? null;
  if (tempo === null) return null;
  const setup = config?.files["setup.toml"];
  return setup && modeOf(setup) === "fixed" ? restingTempo(setup) : Math.round(tempo);
}

/** The USB devices that are not there, each one once, with its names here. */
export function unplugged(engine: Engine | null, config: Config | null): string[] {
  const hardware = config?.files["hardware.toml"];
  const names = new Map<string, Set<string>>();
  for (const [id, port] of Object.entries(engine?.devices ?? {})) {
    const [side = "", name = ""] = id.split(" ");
    const device = (side === "input" ? hardware?.inputs : hardware?.outputs)?.[name];
    // Nobody can plug in a socket.
    if (port !== null || device?.type === "midi_din") continue;
    const key = device?.device ?? "";
    names.set(key, (names.get(key) ?? new Set()).add(name));
  }
  return [...names].flatMap(([device, all]) =>
    device ? [`${device} (${[...all].join(", ")})`] : [...all],
  );
}

export const lateOnes = (load: Load | null, w: Words): Busy[] =>
  Object.entries(load?.outputs ?? {})
    .map(([name, traffic]) => busy(name, traffic, w))
    .filter(({ late }) => late);

/** Lets a long name go to the next line after a `_`. */
export const breakable = (name: string) => name.replaceAll("_", "_\u200b");
