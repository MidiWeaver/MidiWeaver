/** The changes to the scenes: what starts them, and what they send. */
import type { Send, Setup } from "./config";
import { type Doc, renamed } from "./doc";

/** What starts the scenes: a button for each, or one control for all. */
export type Launch =
  | { one: false; of: Record<string, string> }
  | { one: true; from: string; scenes: string[] };

export function launchOf(setup: Setup): Launch {
  const scene = setup.controls?.scene;
  if (scene && Array.isArray(scene.scenes)) {
    return { one: true, from: `${scene.from ?? ""}`, scenes: scene.scenes };
  }
  return { one: false, of: (scene ?? {}) as Record<string, string> };
}

function setLaunch(setup: Setup, launch: Launch) {
  const controls = { ...setup.controls };
  if (launch.one) controls.scene = { from: launch.from, scenes: launch.scenes };
  else if (Object.keys(launch.of).length) controls.scene = launch.of;
  else delete controls.scene;
  if (Object.keys(controls).length) setup.controls = controls;
  else delete setup.controls;
}

/** The file keeps these two words for itself. */
export const isSceneFree = (setup: Setup, name: string) =>
  name !== "from" && name !== "scenes" && !Object.hasOwn(setup.scenes ?? {}, name);

/** Adds a scene, empty or a copy of another one. */
export function addScene(doc: Doc, name: string, from: string | null) {
  const setup = doc["setup.toml"];
  const scene = from === null ? {} : structuredClone(setup.scenes?.[from] ?? {});
  setup.scenes = { ...setup.scenes, [name]: scene };
  setup.start ??= name;
}

export function renameScene(doc: Doc, from: string, to: string) {
  const setup = doc["setup.toml"];
  if (setup.scenes) setup.scenes = renamed(setup.scenes, from, to);
  if (setup.start === from) setup.start = to;
  const launch = launchOf(setup);
  if (launch.one) {
    const scenes = launch.scenes.map((scene) => (scene === from ? to : scene));
    setLaunch(setup, { ...launch, scenes });
  } else setLaunch(setup, { one: false, of: renamed(launch.of, from, to) });
}

export function dropScene(doc: Doc, name: string) {
  const setup = doc["setup.toml"];
  delete setup.scenes?.[name];
  const [next] = Object.keys(setup.scenes ?? {});
  if (next === undefined) {
    // What only makes sense with scenes.
    delete setup.scenes;
    delete setup.start;
    delete setup.resume;
    setLaunch(setup, { one: false, of: {} });
    return;
  }
  if (setup.start === name) setup.start = next;
  const launch = launchOf(setup);
  if (launch.one) {
    // The other positions stay where they are.
    const scenes = launch.scenes.map((scene) => (scene === name ? next : scene));
    setLaunch(setup, { ...launch, scenes });
  } else {
    const { [name]: _, ...of } = launch.of;
    setLaunch(setup, { one: false, of });
  }
}

/** Chooses the button of a scene, or none. A button starts only one. */
export function setButton(doc: Doc, scene: string, button: string | null) {
  const setup = doc["setup.toml"];
  const launch = launchOf(setup);
  if (launch.one) return;
  const all = Object.entries(launch.of);
  const of = Object.fromEntries(all.filter(([name, by]) => name !== scene && by !== button));
  if (button !== null) of[scene] = button;
  setLaunch(setup, { one: false, of });
}

/** One control for all the scenes, or a button for each. */
export function setOne(doc: Doc, isOne: boolean) {
  const setup = doc["setup.toml"];
  if (launchOf(setup).one === isOne) return;
  const scenes = Object.keys(setup.scenes ?? {});
  // There are at least two positions.
  if (scenes.length === 1) scenes.push(...scenes);
  setLaunch(setup, isOne ? { one: true, from: "", scenes } : { one: false, of: {} });
}

export function setPicker(doc: Doc, change: { from?: string; scenes?: string[] }) {
  const setup = doc["setup.toml"];
  const launch = launchOf(setup);
  if (launch.one) setLaunch(setup, { ...launch, ...change });
}

/** Where the messages of a scene are, or those of all of them. */
const holder = (setup: Setup, scene: string | null) =>
  scene === null ? setup : setup.scenes?.[scene];
export const sendsOf = (setup: Setup, scene: string | null): Send[] =>
  holder(setup, scene)?.send ?? [];

export function setSends(doc: Doc, scene: string | null, sends: Send[]) {
  const place = holder(doc["setup.toml"], scene);
  if (!place) return;
  if (sends.length) place.send = sends;
  else delete place.send;
}

export const isEmptySend = ({ bank, program, cc }: Send) =>
  bank === undefined && program === undefined && !Object.keys(cc ?? {}).length;

/** A setting that other scenes send, and this one does not: it stays as they
 * have left it. */
export interface Left {
  /** An output. */
  to: string;
  channel: number;
  /** `null` for the choice of a sound. */
  cc: string | null;
  by: string[];
  /** What the first of them sends. */
  part: Pick<Send, "bank" | "program" | "cc">;
}

function settingsIn(sends: Send[]): Omit<Left, "by">[] {
  return sends.flatMap(({ to, channel, bank, program, cc }) =>
    [to].flat().flatMap((to) => [
      ...(bank === undefined && program === undefined
        ? []
        : [
            {
              to,
              channel,
              cc: null,
              part: {
                ...(bank === undefined ? {} : { bank }),
                ...(program === undefined ? {} : { program }),
              },
            },
          ]),
      ...Object.entries(cc ?? {}).map(([number, value]) => ({
        to,
        channel,
        cc: number,
        part: { cc: { [number]: value } },
      })),
    ]),
  );
}
const sameAs = (a: Omit<Left, "by">) => (b: Omit<Left, "by">) =>
  a.to === b.to && a.channel === b.channel && a.cc === b.cc;

export function leftBy(setup: Setup, scene: string): Left[] {
  const own = settingsIn(sendsOf(setup, scene));
  const found: Left[] = [];
  for (const other of Object.keys(setup.scenes ?? {})) {
    if (other === scene) continue;
    for (const setting of settingsIn(sendsOf(setup, other))) {
      if (own.some(sameAs(setting))) continue;
      const known = found.find(sameAs(setting));
      if (!known) found.push({ ...setting, by: [other] });
      else if (!known.by.includes(other)) known.by.push(other);
    }
  }
  return found;
}

/** Makes a scene send it too. */
export function sendToo(doc: Doc, scene: string, { to, channel, part }: Left) {
  const sends = structuredClone(sendsOf(doc["setup.toml"], scene));
  const block = sends.find((send) => send.to === to && send.channel === channel);
  if (!block) return setSends(doc, scene, [...sends, { to, channel, ...part }]);
  const { cc, ...sound } = part;
  Object.assign(block, sound);
  if (cc) block.cc = { ...block.cc, ...cc };
  setSends(doc, scene, sends);
}
