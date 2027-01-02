/** What someone is doing in the page of the devices. */
import type { Config, Heard, Input, Output, PatchPath, Port } from "./config";
import { type Doc, type Side, brokenUses, hasBrokenStep, isDevice } from "./doc";
import { Draft, type File } from "./draft.svelte";
import { Sends, drafted, holes } from "./drafted";
import type { Link } from "./link.svelte";
import { Log } from "./log.svelte";
import { unfinished } from "./patch";
import { isFrom, isOf } from "./ports";

export type Chosen = { side: Side; name: string } | "pi";
export type Adding = { what: "wired" } | { what: "usb"; port: Port | null };

export class Desk {
  link: Link;
  draft: Draft;
  #chosen = $state.raw<Chosen | null>(null);
  adding = $state.raw<Adding | null>(null);
  /** The last one that was read. */
  file = $state<File>("setup.toml");
  log = new Log(this);

  hardware = $derived.by(() => this.draft.doc["hardware.toml"]);
  locked = $derived.by(() => this.hardware.locked ?? false);
  devices = $derived.by(() => {
    const inputs = Object.entries(this.hardware.inputs ?? {}).filter(([, input]) => isDevice(input));
    const outputs = Object.entries(this.hardware.outputs ?? {});
    const all = [
      ...inputs.map(([name, device]) => ({ side: "inputs" as const, name, device })),
      ...outputs.map(([name, device]) => ({ side: "outputs" as const, name, device })),
    ];
    return all.map((each) => ({
      ...each,
      state: this.link.ports?.[each.side][each.name]?.state ?? null,
    }));
  });
  /** How many devices are not there. */
  away = $derived.by(() => this.devices.filter(({ state }) => state === "away").length);
  fresh = $derived.by(() => this.link.ports?.fresh ?? []);
  /** What the Pi needs to find them. A text, which only changes with what it says. */
  sought = $derived.by(() => {
    const only = ({ type, device, usb_id, usb_serial, usb_path, port }: Output) => ({
      type, device, usb_id, usb_serial, usb_path, port,
    });
    const of = (side: Side) =>
      Object.fromEntries(
        this.devices.filter((each) => each.side === side).map(({ name, device }) => [name, only(device)]),
      );
    return JSON.stringify({ inputs: of("inputs"), outputs: of("outputs") });
  });

  /** The links that no longer fit, by control. */
  broken = $derived.by(() => {
    const { config } = this.link;
    const count: Record<string, number> = {};
    for (const name of Object.keys(this.hardware.inputs ?? {})) {
      const uses = config ? brokenUses(this.draft.doc, name, config).length : 0;
      if (uses) count[name] = uses;
    }
    return count;
  });
  brokenLinks = $derived.by(() => Object.values(this.broken).reduce((sum, count) => sum + count, 0));
  brokenStep = $derived.by(() => Object.values(this.hardware.inputs ?? {}).some(hasBrokenStep));

  /** The lines of the changed patches that are not complete. */
  unfinished = $derived.by(() => {
    const { doc, changed } = this.draft;
    // The server knows better what someone has written.
    const isPatch = (file: string): file is PatchPath => file.startsWith("patches/");
    const patches = changed.filter(isPatch).filter((file) => this.draft.typed(file) === null);
    return patches.reduce((sum, file) => sum + (doc[file] ? unfinished(doc[file]) : 0), 0);
  });

  #sends = new Sends();
  /** The configuration that the draft would make, or the applied one. */
  drawn = $derived.by((): Config | null => {
    const { config } = this.link;
    if (!config) return null;
    const { doc, checked, changed } = this.draft;
    const isRight = changed.length > 0 && checked !== null && !("errors" in checked.config);
    const now = isRight ? (checked.config as Config) : config;
    this.#sends.learn(config);
    if (now !== config) this.#sends.learn(now);
    return drafted(doc, now, this.#sends);
  });
  /** What the setup still needs. */
  holes = $derived.by(() =>
    this.drawn && this.draft.changed.length ? holes(this.draft.doc, this.drawn) : 0,
  );

  constructor(link: Link) {
    this.link = link;
    this.draft = new Draft(link);
  }

  /** `null` once it is no longer in the draft. */
  get chosen(): Chosen | null {
    const chosen = this.#chosen;
    if (chosen === null || chosen === "pi") return chosen;
    return Object.hasOwn(this.hardware[chosen.side] ?? {}, chosen.name) ? chosen : null;
  }

  isChosen(side: Side, name: string): boolean {
    const { chosen } = this;
    return !this.adding && typeof chosen === "object" && chosen?.side === side && chosen.name === name;
  }

  choose(chosen: Chosen | null) {
    this.adding = null;
    this.#chosen = chosen;
  }

  add(adding: Adding) {
    this.#chosen = null;
    this.adding = adding;
  }

  /** Changes something with what the server has said of the patches. */
  change(make: (doc: Doc, config: Config) => void) {
    const { config } = this.link;
    if (config) this.draft.change((doc) => make(doc, config));
  }

  /** Changes the chosen device or control alone. */
  edit(side: Side, name: string, make: (item: Input) => void) {
    this.change((doc) => {
      const item = doc["hardware.toml"][side]?.[name];
      if (item) make(item);
    });
  }

  /** Whether someone presses this button. */
  isPress(heard: Heard, button: string): boolean {
    const input = this.hardware.inputs?.[button];
    const isDown = Number(heard.value ?? 1) > 0;
    return isDown && !!input && isOf(heard, input) && this.isFrom(heard, input.source ?? button);
  }

  isFrom(heard: Heard, device: string): boolean {
    const applied = this.link.config?.files["hardware.toml"];
    return applied !== undefined && isFrom(heard, device, this.draft.doc, applied);
  }
}
