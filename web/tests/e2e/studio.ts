/** A page with an engine that the test plays. */
import type { Page, WebSocketRoute } from "@playwright/test";
import type { Hardware, PatchFile, PatchPath, Setup } from "../../src/lib/config";
import demo from "../demo.json" with { type: "json" };

export const DEVICES = {
  "input controller": "nanoKONTROL MIDI 1",
  "input keyboard": "KeyStep MIDI 1",
  "output drums": "BeatStep MIDI 1",
  "output synth": "ttyAMA0",
};
export const LIVE = {
  scene: "verse" as string | null,
  values: {} as Record<string, number | boolean>,
  messages: { controller: 0, keyboard: 0 },
};
const port = (name: string, path: string, receives = true) => ({
  name: `${name}:${name} MIDI 1`,
  usb: { id: "1234:0001", serial: null, path },
  sends: true,
  receives,
});
export const PORTS = {
  midi: [
    port("nanoKONTROL", "1-1.1"),
    port("KeyStep", "1-1.2"),
    port("BeatStep", "1-1.3"),
    port("Launchpad Mini", "1-1.4"),
  ],
  serial: ["ttyAMA0"],
  problem: null as string | null,
};
export const LOAD = {
  cpu: { engine: 2.1, web: 0.4, system: 9, cores: 4 },
  outputs: {
    drums: { rate: 12, cable: null, late: null },
    synth: { rate: 40, cable: 0.31, late: 0 },
  },
};

type Files = { "hardware.toml"?: Hardware; "setup.toml"?: Setup; [patch: PatchPath]: PatchFile | null };

type Texts = Record<string, string | null>;

export class Studio {
  /** What the page has asked. */
  asked: { call?: string; id?: number; [key: string]: unknown }[] = [];
  /** The drafts that it has sent. */
  drafts: { from: Files; files: Files; texts: Texts; read: Texts }[] = [];
  /** The files as they are written. */
  texts: Texts = {
    "hardware.toml": "[inputs]\n",
    "setup.toml": '# Mine.\nstart = "verse"\n',
    "patches/chord-bass.toml": "[inputs]\n",
  };
  /** What it is told of them. */
  answer: object = { outdated: [], config: demo, texts: { "hardware.toml": "[inputs]\n" } };
  #page: Page;
  #socket: WebSocketRoute | undefined;

  constructor(page: Page) {
    this.#page = page;
  }

  tell(news: object) {
    this.#socket?.send(JSON.stringify(news));
  }

  live(change: Partial<typeof LIVE>) {
    this.tell({ live: { ...LIVE, ...change } });
  }

  /** Something moves on a USB device. */
  hear(name: string, message: object) {
    const { name: port } = PORTS.midi.find((port) => port.name.startsWith(name)) ?? {};
    this.tell({ heard: [{ port, ...message }] });
  }

  /** What was asked last with this name. */
  last(call: string) {
    return this.asked.findLast((asked) => asked.call === call);
  }

  close() {
    void this.#socket?.close();
  }

  async open(first: object[] = [], page = "") {
    await this.#page.route("**/api/session", (route) => route.fulfill({ status: 204 }));
    // What the page would write, without any error.
    await this.#page.route("**/api/check", (route) => {
      this.drafts.push(route.request().postDataJSON());
      return route.fulfill({ json: this.answer });
    });
    await this.#page.route("**/api/texts", (route) => route.fulfill({ json: { texts: this.texts } }));
    await this.#page.routeWebSocket("**/api/live", (socket) => {
      this.#socket = socket;
      socket.onMessage((text) => this.asked.push(JSON.parse(text.toString())));
      const engine = { runs: true, problem: null, scenes: ["verse", "chorus"], devices: DEVICES };
      const news = [{ config: demo }, { engine }, { live: LIVE }, { load: LOAD }, { ports: PORTS }, ...first];
      for (const each of news) this.tell(each);
    });
    await this.#page.goto(`/${page}`);
  }
}
