/** What someone is doing in the page of the setup. */
import { MediaQuery } from "svelte/reactivity";
import { hashOf } from "./bench.svelte";
import { Choice } from "./choice.svelte";
import type { Kind, PatchFile, RouteFile } from "./config";
import type { Desk } from "./desk.svelte";
import { type Doc, choicesOf, fits, followed, pathOf, routesOf } from "./doc";
import { addInput, freePatch } from "./patch-edit";
import { preferences } from "./prefs.svelte";
import * as routes from "./routes";
import type { Place } from "./routes";
import { type Cable, type Route, type Studio, studio } from "./studio";

type What = "inputs" | "params";
/** The end from which a link is drawn. `id` is that of its plug. */
export type Source = { id: string; name: string } & (
  | { what: "control" }
  | { what: "out"; place: Place }
  | { what: "in"; place: Place; into: What; kind: Kind }
);
/** Where it can go. */
export interface Target {
  how: string;
  go: () => void;
}
/** The patch that is about to be added, between these two. */
export interface Choosing {
  from: string | null;
  to: string | null;
}

/** Less than this is a click. */
const MOVED = 6;

export class Board {
  desk: Desk;
  choice: Choice;
  #narrow = new MediaQuery("max-width: 1079px");
  /** `undefined` until someone chooses: then, the one that plays. */
  #looked = $state<string | null | undefined>(undefined);
  source = $state.raw<Source | null>(null);
  /** Where the loose end is on the screen, while it is dragged. */
  loose = $state.raw<[number, number] | null>(null);
  choosing = $state.raw<Choosing | null>(null);
  /** The link that has been clicked. */
  cable = $state.raw<Cable | null>(null);
  /** Whether the settings of the scene are open. */
  isOpen = $state(false);

  config = $derived.by(() => this.desk.drawn);
  scenes = $derived.by(() => Object.keys(this.config?.files["setup.toml"].scenes ?? {}));
  playing = $derived.by(() => this.desk.link.live?.scene ?? null);
  /** The scene that is shown, or `null` for what is in all of them. */
  view = $derived.by(() => {
    const looked = this.#looked;
    if (looked === null || (looked !== undefined && this.scenes.includes(looked))) return looked;
    const first = this.playing ?? this.config?.files["setup.toml"].start;
    return first !== undefined && this.scenes.includes(first) ? first : (this.scenes[0] ?? null);
  });
  studio = $derived.by((): Studio | null =>
    this.config ? studio(this.config, this.view, preferences.words) : null,
  );
  targets = $derived.by(() => this.#targets());

  constructor(desk: Desk) {
    this.desk = desk;
    this.choice = new Choice(
      () => this.studio,
      () => this.#narrow.current,
      () => (this.source ? { all: this.targets, from: this.source.id } : null),
      () => this.stop(),
    );
  }

  /** Too narrow for the cables. */
  get narrow(): boolean {
    return this.#narrow.current;
  }
  get isBusy(): boolean {
    return this.source !== null || this.choosing !== null;
  }

  look(scene: string | null) {
    // Whoever looks at the scene that plays follows it.
    this.#looked = scene === this.playing && scene !== null ? undefined : scene;
    this.rest();
  }

  /** Nothing is chosen, nor being linked. */
  rest() {
    this.choice.clear();
    this.stop();
  }
  stop() {
    this.source = null;
    this.loose = null;
    this.choosing = null;
    this.cable = null;
  }

  /** Changes the draft. */
  change(make: (doc: Doc) => void, gesture = "") {
    this.desk.draft.change(make, gesture);
  }
  /** Changes a route alone. */
  edit(place: Place, make: (route: RouteFile, doc: Doc) => void, gesture = "") {
    this.change((doc) => {
      const route = routes.routeAt(doc, place);
      if (route) make(route, doc);
    }, gesture);
  }

  /** Chooses a route by its place in the file. */
  choose({ scene, at }: Place) {
    let before = 0;
    for (const each of routesOf(this.desk.draft.doc["setup.toml"])) {
      if (each.scene === scene) break;
      before += each.routes.length;
    }
    this.stop();
    this.choice.choose(`m:${before + at}`);
  }

  /** Whether a route cannot play without this one of its plugs. */
  needs(route: Route, plug: string): boolean {
    const { config } = this;
    const { doc } = this.desk.draft;
    const file = routes.routeAt(doc, route.place);
    return !!config && !!file && routes.missing(doc, file, config).includes(plug);
  }

  /** The route that is chosen. */
  chosen = $derived.by((): Route | null => {
    const id = this.choice.chosen;
    return this.studio?.routes.find((route) => route.id === id) ?? null;
  });

  /** A link can come from a control, a group or all of a device. */
  control = ({ id }: { id: string }): Source => ({ what: "control", id, name: id.slice(2) });

  /** Makes a group of buttons, still empty. */
  group() {
    let name = "";
    this.change((doc) => (name = routes.addGroup(doc, "choice")));
    this.stop();
    this.choice.choose(`s:${name}`);
  }

  link(source: Source) {
    this.rest();
    this.source = source;
  }

  /** Draws a link from a plug. Without a movement, it waits for a click. */
  drag(source: Source, event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    this.link(source);
    const from = [event.clientX, event.clientY] as const;
    const watch = new AbortController();
    const { signal } = watch;
    const move = ({ clientX, clientY }: PointerEvent) => {
      if (this.loose || Math.hypot(clientX - from[0], clientY - from[1]) > MOVED) {
        this.loose = [clientX, clientY];
      }
    };
    const drop = ({ clientX, clientY }: PointerEvent) => {
      watch.abort();
      if (!this.loose) return;
      this.loose = null;
      const under = document.elementFromPoint(clientX, clientY)?.closest<HTMLElement>("[data-target]");
      const target = this.targets.get(under?.dataset.target ?? "");
      if (target) target.go();
      else this.stop();
    };
    const cancel = () => {
      watch.abort();
      this.stop();
    };
    window.addEventListener("pointermove", move, { signal });
    window.addEventListener("pointerup", drop, { signal });
    window.addEventListener("pointercancel", cancel, { signal });
  }

  #targets(): Map<string, Target> {
    const all = new Map<string, Target>();
    const { source, config, studio } = this;
    if (!source || !config || !studio) return all;
    const { doc } = this.desk.draft;
    const w = preferences.words;
    const kinds = config.inputs;

    /** Adds a control to an input or a parameter of a route. */
    const plug = (place: Place, into: What, name: string, control: string) => () => {
      this.edit(place, (route, doc) => routes.plugIn(doc, route, into, name, control, config));
      this.choose(place);
    };
    /** Buttons choose together the position that a selector would give. */
    const join = (place: Place, into: What, name: string, now: string[], button: string) => {
      const group = now.find((name) => doc["setup.toml"].selectors?.[name]);
      const go = () => {
        let made = group;
        this.change((doc) => {
          made ??= routes.addGroup(doc, `${name}_choice`);
          const route = routes.routeAt(doc, place);
          if (route) routes.plugIn(doc, route, into, name, made, config);
          routes.addButton(doc, made, button, choicesOf(doc, made, config).size);
        });
        this.stop();
        this.choice.choose(`s:${made}`);
      };
      const isIn = group !== undefined && button in (doc["setup.toml"].selectors?.[group] ?? {});
      return isIn ? null : { how: group ? w.board.joins(group) : w.board.withButtons, go };
    };
    const how = (now: string[], isAlone: boolean) => {
      if (!now.length) return w.board.here;
      return isAlone ? w.board.replaces(w.and(now)) : w.board.alongside(w.and(now));
    };

    if (source.what === "control") {
      const kind = kinds[source.name];
      if (!kind) return all;
      for (const { id, place, use } of studio.routes) {
        const route = routes.routeAt(doc, place);
        if (!route) continue;
        const offer = (into: What, name: string, wants: Kind, now: string[], isAlone: boolean) => {
          if (now.includes(source.name)) return;
          let target: Target | null = null;
          if (fits(kind, wants)) {
            target = { how: how(now, isAlone), go: plug(place, into, name, source.name) };
          } else if (kind === "on_off" && wants === "selector") {
            target = join(place, into, name, now, source.name);
          }
          if (target) all.set(`p:${id.slice(2)}|${name}`, target);
        };
        for (const { name, kind, names, single } of routes.endsOf(doc, route, "inputs", config)) {
          offer("inputs", name, kind, names, single);
        }
        for (const [name, param] of Object.entries(routes.paramsOf(doc, use))) {
          const wants = followed(param);
          if (!wants || routes.isInner(doc, use, name)) continue;
          const now = routes.followedBy(doc, route, name);
          offer("params", name, wants, now === null ? [] : [now], true);
        }
      }
      for (const { name } of studio.outputs) {
        const direct = () => this.add("thru", source.name, name);
        const through = () => this.#ask({ from: source.name, to: name });
        const target =
          kind === "midi"
            ? { how: w.board.direct, go: direct }
            : { how: w.board.through, go: through };
        all.set(`x:${name}`, target);
      }
      all.set("new", { how: "", go: () => this.#ask({ from: source.name, to: null }) });
      return all;
    }

    const { place } = source;
    const route = routes.routeAt(doc, place);
    if (!route) return all;
    if (source.what === "out") {
      const ends = routes.endsOf(doc, route, "outputs", config);
      const now = ends.find(({ name }) => name === source.name)?.names ?? [];
      for (const { name } of studio.outputs) {
        if (now.includes(name)) continue;
        const go = () => {
          this.edit(place, (route, doc) => routes.plugOut(doc, route, source.name, name, config));
          this.choose(place);
        };
        all.set(`x:${name}`, { how: now.length ? w.board.too : w.board.here, go });
      }
      return all;
    }
    const { into, name, kind } = source;
    const ends = routes.endsOf(doc, route, "inputs", config);
    const followedNow = routes.followedBy(doc, route, name);
    const now =
      into === "inputs"
        ? (ends.find((end) => end.name === name)?.names ?? [])
        : [followedNow].filter((name) => name !== null);
    for (const [control, gives] of Object.entries(kinds)) {
      if (now.includes(control)) continue;
      const fitting = fits(gives, kind) && { how: w.board.here, go: plug(place, into, name, control) };
      const joining =
        gives === "on_off" && kind === "selector" && join(place, into, name, now, control);
      const target = fitting || joining;
      if (target) all.set(`s:${control}`, target);
    }
    return all;
  }

  #ask(choosing: Choosing) {
    this.rest();
    this.choosing = choosing;
  }
  /** Asks for a patch, linked to nothing yet. */
  askPatch() {
    this.#ask({ from: null, to: null });
  }

  /** Where a patch goes when nobody has said it. */
  #out(to: string | null): string | null {
    const outputs = Object.keys(this.desk.hardware.outputs ?? {});
    return to ?? (outputs.length === 1 ? (outputs[0] ?? null) : null);
  }

  /** Adds a route to the scene that is shown. */
  add(use: string, from: string | null, to: string | null) {
    const { config } = this;
    if (!config) return;
    let place: Place | null = null;
    this.change((doc) => {
      const route = routes.newRoute(doc, use, from, this.#out(to), config);
      place = routes.addRoute(doc, this.view, route);
    });
    if (place) this.choose(place);
  }

  /** Makes a patch for the two ends that are chosen, and opens it. Returns its
   * name. */
  create(): string | null {
    const { config, choosing } = this;
    if (!config || !choosing) return null;
    const { from, to } = choosing;
    const kind = (from === null ? undefined : config.inputs[from]) ?? "midi";
    const name = freePatch(this.desk.draft.doc, "patch", config);
    this.change((doc) => {
      const file: PatchFile = { inputs: {}, outputs: { out: "midi" } };
      const input = addInput(file, kind, false);
      file.flows = [{ from: input, to: "out" }];
      doc[pathOf(name)] = file;
      routes.addRoute(doc, this.view, routes.newRoute(doc, name, from, this.#out(to), config));
    });
    this.stop();
    return name;
  }

  /** Removes the link that has been clicked. */
  cut() {
    const { cable, config, studio } = this;
    if (!cable || !config || !studio) return;
    const isOutput = cable.from.startsWith("q:");
    const [id = "", plug = ""] = (isOutput ? cable.from : cable.to).slice(2).split("|");
    const route = studio.routes.find((route) => route.id === `m:${id}`);
    if (!route) return;
    const other = isOutput ? (cable.end.slice(2).split("|")[0] ?? "") : cable.from.slice(2);
    this.unplug(route.place, isOutput ? "outputs" : "inputs", plug, other);
    this.stop();
  }

  unplug(place: Place, side: "inputs" | "outputs", plug: string, name: string) {
    const { config } = this;
    if (!config) return;
    this.edit(place, (route, doc) => {
      const end = routes.endsOf(doc, route, side, config).find((end) => end.name === plug);
      if (end) {
        const names = end.names.filter((other) => other !== name);
        routes.setEnd(doc, route, side, plug, names, config);
        return;
      }
      const param = routes.paramsOf(doc, routes.useOf(route))[plug];
      const isNeeded = param && param.default === undefined;
      if (param) routes.setParam(route, plug, isNeeded ? routes.startOf(param) : undefined);
    });
  }

  drop(place: Place) {
    this.change((doc) => routes.dropRoute(doc, place));
    this.rest();
  }

  /** Opens a patch in its own page. */
  openPatch(name: string) {
    location.hash = hashOf(name);
  }
}
