/** What is plugged in, and which device of the file it is. */
import type { Hardware, Heard, Input, Output, Port, Ports } from "./config";
import { type Doc, cleanName, isDevice } from "./doc";
import { pinsOf } from "./wiring";

/** The ports that a device designates, as the engine finds them: those with
 * exactly its name, or else those whose name contains it. */
export function matching(ports: Port[], device: Output): Port[] {
  const wanted = (device.device ?? "").toLowerCase();
  const all = ports.filter(
    ({ usb }) =>
      (device.usb_id === undefined || device.usb_id === usb?.id) &&
      (device.usb_serial === undefined || device.usb_serial === usb?.serial) &&
      (device.usb_path === undefined || device.usb_path === usb?.path),
  );
  const exact = all.filter(({ name }) => name.toLowerCase() === wanted);
  return exact.length ? exact : all.filter(({ name }) => name.toLowerCase().includes(wanted));
}

const inputs = (ports: Ports) => ports.midi.filter(({ sends }) => sends);
const outputs = (ports: Ports) => ports.midi.filter(({ receives }) => receives);
export const portsFor = (ports: Ports, isOutput: boolean) =>
  isOutput ? outputs(ports) : inputs(ports);

/** `null` when nothing can tell. */
export type State = "here" | "away" | "several" | null;

export function stateOf(ports: Ports | null, device: Output, isOutput: boolean): State {
  if (!ports) return null;
  if (device.type === "midi_din") {
    // Nobody knows what is plugged into the socket.
    return ports.serial.includes(device.port ?? "ttyAMA0") ? null : "away";
  }
  if (ports.problem !== null) return null;
  const { length } = matching(portsFor(ports, isOutput), device);
  return length === 1 ? "here" : length ? "several" : "away";
}

/** The part of the name that is that of the device, if it is enough. */
export function shortName(ports: Port[], port: Port): string {
  const [device = "", rest] = port.name.split(":");
  if (rest === undefined || !device) return port.name;
  return matching(ports, { type: "midi", device }).length === 1 ? device : port.name;
}

/** A name for the files. */
export function nameFor(port: Port): string {
  const [device = ""] = port.name.split(":");
  const [word = ""] = device.trim().split(/\s+/);
  return cleanName(word.toLowerCase()).replace(/^_+|_+$/g, "") || "device";
}

/** Those that nothing in the file designates. */
export function fresh(ports: Ports | null, hardware: Hardware): Port[] {
  if (!ports) return [];
  const devices = [
    ...Object.values(hardware.inputs ?? {}).filter(isDevice),
    ...Object.values(hardware.outputs ?? {}),
  ].filter(({ type }) => type === "midi");
  const known = new Set(devices.flatMap((device) => matching(ports.midi, device)));
  // The one of ALSA is not a device.
  return ports.midi.filter((port) => !known.has(port) && !port.name.startsWith("Midi Through"));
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
export function isFrom(heard: Heard, name: string, doc: Doc, applied: Hardware, ports: Ports | null) {
  const device = doc["hardware.toml"].inputs?.[name];
  if (!device) return false;
  if (heard.input !== undefined) {
    const known = applied.inputs?.[heard.input];
    if (device.type !== "midi_din") return known !== undefined && wire(known) === wire(device);
    return known?.type === "midi_din" && (known.port ?? "ttyAMA0") === (device.port ?? "ttyAMA0");
  }
  if (device.type !== "midi" || heard.port === undefined || !ports) return false;
  return matching(inputs(ports), device).some((port) => port.name === heard.port);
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
