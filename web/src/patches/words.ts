import type { ParamFile, PatchNode, PlugFile } from "../lib/config";
import { type NodeName, type Point, nameOf, plugKind, plugSize } from "../lib/patch";
import type { Words } from "../lib/words";

type Pair = [string, string];

/** The name of a kind of node, and what it does. */
export function wordsOf(name: NodeName, w: Words): Pair {
  if (name === "calc") return w.patch.calc;
  const all: Partial<Record<NodeName, Pair>> = { ...w.devices.steps, ...w.patch.nodes };
  return all[name] ?? [name, ""];
}

export function nodeWords(node: PatchNode, w: Words): Pair {
  const name = nameOf(node);
  if (name === null) return [node.node, ""];
  const [title, help] = wordsOf(name, w);
  const calculations: Record<string, string> = w.patch.calculations;
  return [calculations[node.node] ?? title, help];
}

export function kindText(kind: Point | string, w: Words): string {
  const types: Record<string, string> = { ...w.types, ...w.patch.types };
  return types[kind ?? ""] ?? w.patch.settings[kind ?? ""] ?? kind ?? "";
}

export const plugText = (plug: PlugFile, w: Words): string => {
  const size = plugSize(plug);
  return size === null ? kindText(plugKind(plug), w) : w.patch.choices(size);
};
export const paramText = (param: ParamFile, w: Words): string =>
  param.options ? w.patch.choices(param.options.length) : kindText(param.type, w);
