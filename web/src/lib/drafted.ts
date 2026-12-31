/** What the page draws of a draft.
 *
 * Only the server knows all that a route sends. Until it has answered, or while
 * something is still wrong in the draft, what is known of the same route, or of
 * the same patch, is shown. */
import type { Config, Patch, RouteFile, Sent } from "./config";
import { type Doc, aboutPatch, patchesOf, pathOf, routesOf } from "./doc";
import { endsOf, kindsOf, missing, useOf } from "./routes";
import { text } from "./same";
import { isEmptySend, launchOf, sendsOf } from "./scenes";

/** Everything on which the messages of a route depend. */
function keyOf(doc: Doc, route: RouteFile, config: Config): string {
  const linked = (side: "inputs" | "outputs") =>
    endsOf(doc, route, side, config).map(({ name, names }) => [name, names.length > 0]);
  const file = doc[pathOf(useOf(route))];
  return text([useOf(route), file, route.params, linked("inputs"), linked("outputs")]);
}

/** Those of the patches of the system need no answer. */
function systemSends(use: string, params: Record<string, unknown> = {}): Sent[] | null {
  const reads = ["in", ...Object.keys(params)];
  const channel = typeof params.channel === "number" ? params.channel : null;
  const sent = (type: Sent["type"], number: unknown = null): Sent => ({
    port: "out",
    channel,
    type,
    number: typeof number === "number" ? number : null,
    reads,
  });
  switch (use) {
    case "thru":
    case "set_channel":
      return [sent("note"), sent("other")];
    case "to_cc":
      return [sent("cc", params.cc)];
    case "to_note":
      return [sent("note", params.note)];
    default:
      return null;
  }
}

/** What each route is known to send. */
export class Sends {
  #routes = new Map<string, Sent[]>();
  #patches = new Map<string, Sent[]>();

  learn(config: Config) {
    const doc: Doc = config.files;
    const files = routesOf(doc["setup.toml"]);
    const seen = new Map<string | null, number>();
    for (const { scene, sends } of config.routes) {
      const at = seen.get(scene) ?? 0;
      seen.set(scene, at + 1);
      const route = files.find((each) => each.scene === scene)?.routes[at];
      if (!route) continue;
      this.#routes.set(keyOf(doc, route, config), sends);
      this.#patches.set(useOf(route), sends);
    }
  }

  of(doc: Doc, route: RouteFile, config: Config): Sent[] {
    const use = useOf(route);
    const known =
      this.#routes.get(keyOf(doc, route, config)) ??
      systemSends(use, route.params) ??
      this.#patches.get(use);
    if (known) return known;
    const reads = endsOf(doc, route, "inputs", config).map(({ name }) => name);
    return endsOf(doc, route, "outputs", config).map(({ name }) => ({
      port: name,
      channel: null,
      type: "other",
      number: null,
      reads,
    }));
  }
}

/** The configuration that a draft would make. */
export function drafted(doc: Doc, config: Config, sends: Sends): Config {
  const system = Object.entries(config.patches).filter(([, patch]) => patch.system);
  const own = patchesOf(doc).flatMap((name): [string, Patch][] => {
    const patch = aboutPatch(doc, name, config);
    return patch ? [[name, patch]] : [];
  });
  return {
    files: doc,
    inputs: kindsOf(doc),
    patches: Object.fromEntries([...system, ...own]),
    routes: routesOf(doc["setup.toml"]).flatMap(({ scene, routes }) =>
      routes.map((route) => ({ scene, sends: sends.of(doc, route, config) })),
    ),
    warnings: config.warnings,
  };
}

/** What is left to do in the setup before it can be applied. */
export function holes(doc: Doc, config: Config): number {
  const setup = doc["setup.toml"];
  const scenes = Object.keys(setup.scenes ?? {});
  const plugs = routesOf(setup)
    .flatMap(({ routes }) => routes)
    .reduce((sum, route) => sum + missing(doc, route, config).length, 0);
  const groups = Object.values(setup.selectors ?? {}).filter((all) => !Object.keys(all).length);
  const sends = [null, ...scenes].flatMap((scene) => sendsOf(setup, scene)).filter(isEmptySend);
  const empty = scenes.filter(
    (scene) => !setup.scenes?.[scene]?.routes?.length && !sendsOf(setup, scene).length,
  );
  const launch = launchOf(setup);
  const { clock } = setup;
  const unset = [
    launch.one && !launch.from,
    clock?.from === "",
    typeof clock?.tempo === "object" && !clock.tempo.from,
  ].filter(Boolean);
  return plugs + groups.length + sends.length + empty.length + unset.length;
}
