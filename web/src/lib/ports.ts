/** The devices, and what comes from them. */
import type { Hardware, Heard, Input, Output, Port } from "./config";
import { type Doc, cleanName } from "./doc";
import { pinsOf } from "./wiring";

/** A name for the files. */
export function nameFor(port: Port): string {
  const [device = ""] = port.name.split(":");
  const [word = ""] = device.trim().split(/\s+/);
  return cleanName(word.toLowerCase()).replace(/^_+|_+$/g, "") || "device";
}

/** What can designate a device, from the least precise. */
export const WAYS = ["name", "model", "unit", "socket"] as const;
export type Way = (typeof WAYS)[number];

export function wayOf(device: Output): Way {
  if (device.usb_path !== undefined) return "socket";
  if (device.usb_serial !== undefined) return "unit";
  return device.usb_id !== undefined ? "model" : "name";
}

/** Designates a device in another way. */
export function designate(device: Output, way: Way, usb: Port["usb"]) {
  delete device.usb_id;
  delete device.usb_serial;
  delete device.usb_path;
  if (way === "model" && usb) device.usb_id = usb.id;
  if (way === "unit" && usb?.serial) device.usb_serial = usb.serial;
  if (way === "socket" && usb) device.usb_path = usb.path;
}

/** Where something is wired, to find it under another name. */
const wire = (input: Input) =>
  [input.type, input.chip, input.bus, input.address, input.channel, ...pinsOf(input)].join(" ");

/** Whether it comes from this device of the draft. `applied` is what the engine
 * runs, whose names it gives. */
export function isFrom(heard: Heard, name: string, doc: Doc, applied: Hardware): boolean {
  const device = doc["hardware.toml"].inputs?.[name];
  if (!device) return false;
  if (heard.input !== undefined) {
    const known = applied.inputs?.[heard.input];
    if (device.type !== "midi_din") return known !== undefined && wire(known) === wire(device);
    return known?.type === "midi_din" && (known.port ?? "ttyAMA0") === (device.port ?? "ttyAMA0");
  }
  return heard.from?.includes(name) ?? false;
}

/** Whether it is the message of this control. */
export function isOf(heard: Heard, control: Input): boolean {
  return (
    heard.type === control.type &&
    (control.source === undefined ||
      (heard.channel === control.channel &&
        heard.cc === control.cc &&
        heard.note === control.note))
  );
}
