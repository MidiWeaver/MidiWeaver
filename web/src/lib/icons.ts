/** One path each, in a square of 24, drawn with a round line of 2. */
export const ICONS = {
  knob: "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0-17 0M12.5 11.5L16 8",
  center_knob:
    "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0-17 0M12 11V7M7.5 16.5v.01M16.5 16.5v.01",
  wheel: "M8 3h8v18h-8zM8 10h8M8 14h8",
  button: "M4 4h16v16h-16zM8.5 12a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0-7 0",
  switch: "M8 6h8a6 6 0 0 1 0 12h-8a6 6 0 0 1 0-12M13.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0",
  pad: "M4 4h6v6h-6zM14 4h6v6h-6zM4 14h6v6h-6zM14 14h6v6h-6z",
  selector:
    "M6.5 15a5.5 5.5 0 1 0 11 0a5.5 5.5 0 1 0-11 0M12 15V12.5M12 4v.01M4.6 7.4v.01M19.4 7.4v.01M2 15v.01M22 15v.01",
  pedal: "M3 20h18M4 16L20 7M12 20v-8",
  encoder:
    "M8.5 12a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0-7 0M4 9a8.5 8.5 0 0 1 16 0M20 15a8.5 8.5 0 0 1-16 0M20.5 4.5V9H16M3.5 19.5V15H8",
  midi: "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M7.5 13v.01M8.8 9.3v.01M12 7.8v.01M15.2 9.3v.01M16.5 13v.01",
  keyboard: "M2 6h20v12h-20zM7 6v6M12 6v6M17 6v6",
  controller: "M5 3v18M12 3v18M19 3v18M3 8h4M10 15h4M17 10h4",
  synth: "M3 4h18v16h-18zM7.5 8.5v.01M12 8.5v.01M16.5 8.5v.01M3 13h18M9 13v7M15 13v7",
  drums: "M3 8a9 4 0 1 0 18 0a9 4 0 1 0-18 0M3 8v8a9 4 0 0 0 18 0V8",
  computer: "M4 5h16v11h-16zM2 20h20",
  usb: "M12 21V3M9 6l3-3l3 3M12 17l-5-3v-4M12 14l5-3V8M7 8.5v.01",
  pi: "M6 6h12v12h-12zM9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4",
  funnel: "M4 5h16l-6.5 8v6l-3 2v-8z",
  nofunnel: "M8.5 5H20l-5 6.2M10.5 13v8l3-2v-4M10.5 13L4 5M3 2.5L21 20.5",
  sound: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11",
  lock: "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3",
  plugged: "M9 2.5v5M15 2.5v5M6 7.5h12v3.5a6 6 0 0 1-12 0zM12 17v4.5",
  unplugged:
    "M9 2.5v5M15 2.5v5M9.5 7.5H18v3.5a6 6 0 0 1-.8 3M14 16.7A6 6 0 0 1 6 11V7.5M12 17v4.5M3 2.5L21 20.5",
  time: "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0-17 0M12 7v5l3.5 2",
  list: "M4 6h10M4 12h16M4 18h13",
  close: "M6 6l12 12M18 6L6 18",
  follows: "M6 4v9h11M13 9l4 4l-4 4",
  back: "M15 5l-7 7l7 7",
  help: "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M9.5 9.6a2.6 2.6 0 1 1 3.7 2.4q-1.2.6-1.2 1.8M12 17v.01",
  globe: "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18",
  sun: "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.4 1.4M17.6 17.6L19 19M19 5l-1.4 1.4M6.4 17.6L5 19",
  moon: "M20 14.5A8.5 8.5 0 0 1 9.5 4A8.5 8.5 0 1 0 20 14.5Z",
} as const;

export type IconName = keyof typeof ICONS;

export const isIcon = (name: string | undefined): name is IconName =>
  name !== undefined && Object.hasOwn(ICONS, name);
