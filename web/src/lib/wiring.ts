/** The 40 pins of the Pi, and what is wired to them. */
import type { Hardware, Input } from "./config";
import { type Side, isWired } from "./doc";

/** In pairs, the same on the Pi 3, 3+, 4 and 5. A number is that of a GPIO. */
export const HEADER: (number | "3V3" | "5V" | "GND")[] = [
  "3V3", "5V", 2, "5V", 3, "GND", 4, 14, "GND", 15, 17, 18, 27, "GND", 22, 23, "3V3", 24, 10, "GND",
  9, 25, 11, 8, "GND", 7, 0, 1, 5, "GND", 6, 12, 13, "GND", 19, 16, 26, 20, "GND", 21,
];

/** They identify the boards that are plugged on the header. */
export const RESERVED = [0, 1];
/** Those of the buses and of the serial port: they are kept for them. */
const BUSES: Record<number, string> = {
  2: "I2C", 3: "I2C", 7: "SPI", 8: "SPI", 9: "SPI", 10: "SPI", 11: "SPI", 14: "MIDI OUT", 15: "MIDI IN",
};
/** The usual one first. */
const INTERRUPTS = [17, 22, 23, 24, 25, 26, 27, 5, 6, 12, 13, 16, 4];

export const gpio = (pin: string | undefined): number | null => {
  const number = /^GPIO(\d+)$/.exec(pin ?? "")?.[1];
  return number === undefined ? null : Number(number);
};

/** The number of a pin on the header, from 1. */
export const place = (number: number) => HEADER.indexOf(number) + 1;

/** The ground that is the nearest to a pin of the header. */
export function groundNear(pin: number): number {
  const row = (place: number) => Math.floor((place - 1) / 2);
  const grounds = HEADER.flatMap((name, at) => (name === "GND" ? [at + 1] : []));
  const far = (ground: number) => Math.abs(row(ground) - row(pin));
  return grounds.reduce((best, ground) => (far(ground) < far(best) ? ground : best));
}

export const pinsOf = (input: Input): string[] => input.pins ?? (input.pin ? [input.pin] : []);

/** The usual serial port has two names: it depends on the Pi and its settings. */
const isHeader = (port = "ttyAMA0") => port === "ttyAMA0" || port === "ttyS0";

/** The serial ports that are left for a DIN socket, the usual one first. `known`
 * are those of the Pi: without any, it has to be enabled. */
export function freeSerial(hardware: Hardware, side: Side, known: string[]): string[] {
  const all = Object.values(hardware[side] ?? {}).filter(({ type }) => type === "midi_din");
  const used = all.map(({ port }) => port ?? "ttyAMA0");
  const isFree = (port: string) =>
    !used.some((other) => other === port || (isHeader(other) && isHeader(port)));
  return (known.length ? known : ["ttyAMA0"]).filter(isFree);
}

/** What uses each GPIO, with a name of the file or that of a chip. */
export function users(hardware: Hardware): Map<number, string> {
  const used = new Map<number, string>();
  for (const [pin, name] of Object.entries(BUSES)) used.set(Number(pin), name);
  const inputs = Object.entries(hardware.inputs ?? {});
  const outputs = Object.entries(hardware.outputs ?? {});
  for (const [all, pin] of [[outputs, 14], [inputs, 15]] as const) {
    for (const [name, { type, port }] of all) {
      if (type === "midi_din" && isHeader(port)) used.set(pin, name);
    }
  }
  for (const [name, input] of inputs) {
    if (input.type === "adc") {
      const [bus, select = "0"] = (input.bus ?? "spi0.0").replace("spi", "").split(".");
      const second = [18, 17, 16].slice(0, Number(select) + 1).concat(19, 20, 21);
      const pins = bus === "0" ? [7, 8, 9, 10, 11] : bus === "1" ? second : [];
      for (const pin of pins) used.set(pin, "MCP3008");
    } else if (isWired(input) && input.chip) {
      const interrupt = gpio(input.interrupt);
      if (interrupt !== null) used.set(interrupt, input.chip.toUpperCase());
    } else if (isWired(input)) {
      for (const pin of pinsOf(input)) used.set(gpio(pin) ?? -1, name);
    }
  }
  return used;
}

/** Whether something else can be wired there. */
export const isFreePin = (pin: number, used: Map<number, string>) =>
  !RESERVED.includes(pin) && !used.has(pin);

/** The keys of a chip that the file already has, or of a first one. `null` if no
 * GPIO is left for its interrupt. */
export function expander(hardware: Hardware): Partial<Input> | null {
  const known = Object.values(hardware.inputs ?? {}).find(({ chip }) => chip === "mcp23017");
  if (known) {
    const { chip, bus, address, interrupt } = known;
    return { chip, bus, ...(address === undefined ? {} : { address }), interrupt };
  }
  const used = users(hardware);
  const free = INTERRUPTS.find((pin) => isFreePin(pin, used));
  return free === undefined
    ? null
    : { chip: "mcp23017", bus: "i2c-1", interrupt: `GPIO${free}` };
}

/** The bus of the potentiometers. */
export const adcBus = (hardware: Hardware) =>
  Object.values(hardware.inputs ?? {}).find(({ type }) => type === "adc")?.bus ?? "spi0.0";

/** The places of a chip, each with the name of what is there. */
export function places(hardware: Hardware, chip: "mcp3008" | "mcp23017") {
  const inputs = Object.entries(hardware.inputs ?? {});
  if (chip === "mcp3008") {
    const bus = adcBus(hardware);
    return Array.from({ length: 8 }, (_, channel) => ({
      pin: `CH${channel}`,
      user: inputs.find(
        ([, input]) => input.type === "adc" && input.bus === bus && input.channel === channel,
      )?.[0],
    }));
  }
  const { bus, address = 0x20 } = expander(hardware) ?? {};
  // Pin 7 of each side can only be an output.
  return ["GPA", "GPB"].flatMap((side) =>
    Array.from({ length: 7 }, (_, number) => ({
      pin: `${side}${number}`,
      user: inputs.find(
        ([, input]) =>
          input.chip === chip &&
          input.bus === bus &&
          (input.address ?? 0x20) === address &&
          pinsOf(input).includes(`${side}${number}`),
      )?.[0],
    })),
  );
}

/** The number of a pin on its chip. */
export function chipPin(pin: string): number {
  const number = Number(pin.at(-1));
  if (pin.startsWith("CH") || pin.startsWith("GPB")) return number + 1;
  return number + 21;
}
