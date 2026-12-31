/** A page with an engine that the test plays. */
import type { Page, WebSocketRoute } from "@playwright/test";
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
export const LOAD = {
  cpu: { engine: 2.1, web: 0.4, system: 9, cores: 4 },
  outputs: {
    drums: { rate: 12, cable: null, late: null },
    synth: { rate: 40, cable: 0.31, late: 0 },
  },
};

export class Studio {
  /** What the page has asked. */
  asked: unknown[] = [];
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

  close() {
    void this.#socket?.close();
  }

  async open(first: object[] = []) {
    await this.#page.route("**/api/session", (route) => route.fulfill({ status: 204 }));
    await this.#page.routeWebSocket("**/api/live", (socket) => {
      this.#socket = socket;
      socket.onMessage((text) => this.asked.push(JSON.parse(text.toString())));
      const engine = { runs: true, problem: null, scenes: ["verse", "chorus"], devices: DEVICES };
      const news = [{ config: demo }, { engine }, { live: LIVE }, { load: LOAD }, ...first];
      for (const each of news) this.tell(each);
    });
    await this.#page.goto("/");
  }
}
