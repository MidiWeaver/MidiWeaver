import type { Use } from "../lib/doc";
import type { Words } from "../lib/words";

/** Where a name is used, in words. `full` also says which plug it goes to. */
export function usesText(use: Use, w: Words, full = true): string {
  const { scene, what, patch = "", at = "" } = use;
  const where = scene ?? w.everyBadge;
  switch (what) {
    case "route": {
      const name = w.systemPatches[patch]?.[0] ?? patch;
      return full && at && at !== "in" && at !== "out"
        ? `${name}, ${at} (${where})`
        : `${name} (${where})`;
    }
    case "send":
      return `${w.devices.send} (${where})`;
    case "scene":
      return w.devices.starts(at);
    case "choice":
      return w.devices.choosesScene;
    case "group":
      return w.devices.inGroup(at);
    case "tempo":
      return w.devices.setsTempo;
    case "clock":
      return w.devices.clock;
    case "play":
      return w.devices.plays;
    case "panic":
      return w.devices.panics;
    case "live":
      return w.devices.locks;
  }
}

/** What goes with a device or a control that is deleted. */
export function deletedText(controls: number, links: number, routes: string[], w: Words): string {
  const d = w.devices;
  const all = [
    ...(controls ? [d.controlCount(controls)] : []),
    ...(links ? [d.linkCount(links)] : []),
  ];
  return [
    ...(all.length ? [d.deletedWith(all.join(", "))] : []),
    ...(routes.length ? [d.deletedRoutes([...new Set(routes)].join(" ; "))] : []),
  ].join(" ");
}
