/** What the page receives from `midiweaver web`, and asks of it. */
import type {
  Config,
  Engine,
  Heard,
  Live,
  Load,
  PatchFile,
  Ports,
  Problem,
  Stage,
  Trial,
} from "./config";
import type { Played } from "./ears.svelte";
import type { Noted } from "./log";

/** How long a value stays shown after a move, and a plug after a message. */
const MOVED = 2000;
const HEARD = 250;
const AGAIN = 2000;

type News = {
  stage?: Stage;
  config?: Config | { errors: Problem[] };
  engine?: Engine;
  live?: Live | null;
  load?: Load;
  ports?: Ports | null;
  heard?: Heard[];
  log?: Noted[];
  trial?: Trial;
  sound?: { id: number; played: Played[] };
  failed?: string;
};

/** Names that are forgotten after a while. */
class Recent {
  names = $state<Record<string, true>>({});
  #timers = new Map<string, ReturnType<typeof setTimeout>>();
  #time: number;

  constructor(time: number) {
    this.#time = time;
  }

  add(name: string) {
    clearTimeout(this.#timers.get(name));
    if (!this.names[name]) this.names[name] = true;
    this.#timers.set(
      name,
      setTimeout(() => delete this.names[name], this.#time),
    );
  }
}

interface Listener {
  pins: boolean;
  hear: (heard: Heard) => void;
}

export class Link {
  /** Whether this browser has given the code. `null` until it is known. */
  known = $state<boolean | null>(null);
  online = $state(false);
  config = $state.raw<Config | null>(null);
  errors = $state.raw<Problem[]>([]);
  /** The files as they were written when they were last asked for. */
  texts = $state.raw<Record<string, string> | null>(null);
  #reading = 0;
  engine = $state.raw<Engine | null>(null);
  live = $state.raw<Live | null>(null);
  load = $state.raw<Load | null>(null);
  stage = $state.raw<Stage | null>(null);
  /** It has just ended, and nobody has gone back to the page yet. */
  over = $state(false);
  /** `null` when nothing can tell, such as without an engine. */
  ports = $state.raw<Ports | null>();
  /** Of the patch that this page tries. */
  trial = $state.raw<Trial | null>(null);
  /** Why the last request was refused. */
  failed = $state("");
  /** The controls that move, and the devices that send. */
  moved = new Recent(MOVED);
  heard = new Recent(HEARD);
  /** Who wants to hear what comes from the devices. */
  #listeners = new Set<Listener>();
  /** Who sees all that goes through the engine. */
  #logger: ((lines: Noted[]) => void) | null = null;
  /** Who hears what the trial plays. */
  hear: (played: Played[]) => void = () => {};
  /** Changes when the Pi has forgotten what this page asked. */
  session = $state(0);
  #tried = 0;
  #socket: WebSocket | null = null;
  #again: ReturnType<typeof setTimeout> | undefined;

  /** Goes on until the page is closed. While nobody sees it, the Pi rests. */
  start() {
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) this.#stop();
      else void this.#open();
    });
    void this.#open();
  }

  /** Gives the code. Returns whether it is right, or `null` without an answer. */
  async enter(code: string): Promise<boolean | null> {
    try {
      const { status } = await fetch("/api/session", { method: "POST", body: code });
      if (status === 401) return false;
      if (status !== 204) return null;
    } catch {
      return null;
    }
    void this.#open();
    return true;
  }

  changeScene(name: string) {
    this.#ask({ call: "scene", name });
  }

  /** Locks every page, or unlocks them. */
  setStage(on: boolean) {
    this.#ask({ call: "stage", on });
  }

  panic() {
    this.#ask({ call: "panic" });
  }

  /** Asks for the files as they are written. */
  async readTexts() {
    const turn = ++this.#reading;
    try {
      const answer = await fetch("/api/texts", { method: "POST" });
      if (answer.ok && turn === this.#reading) this.texts = (await answer.json()).texts;
    } catch {
      // The page says that it is no longer connected.
    }
  }

  /** Tries a patch alone, or nothing any more. Returns what the answers have. */
  try(patch: PatchFile | null, tempo = "", sound = false): number {
    this.trial = null;
    this.#send({ call: "try", patch, tempo, sound, id: ++this.#tried });
    return this.#tried;
  }

  /** Without `velocity`, releases the key. */
  play(input: string, note: number, velocity?: number) {
    this.#send({ call: "play", input, note, velocity });
  }

  /** Moves an input or a parameter (`$name`) of the trial. */
  turn(name: string, value: number) {
    this.#send({ call: "turn", name, value });
  }

  /** Asks which ports these devices are: the answer is in `ports`. */
  find(devices: object) {
    this.#send({ call: "devices", ...devices });
  }

  /** Gives everything that comes from the devices, and with `pins` the free pins
   * of the Pi whose contact closes. Returns what ends it. */
  listen(hear: (heard: Heard) => void, pins = false): () => void {
    const listener = { hear, pins };
    this.#listeners.add(listener);
    this.#listen();
    return () => {
      this.#listeners.delete(listener);
      this.#listen();
    };
  }

  /** Gives all that the engine receives and sends. Returns what ends it. */
  log(see: (lines: Noted[]) => void): () => void {
    this.#logger = see;
    this.#send({ call: "log", on: true });
    return () => {
      this.#logger = null;
      this.#send({ call: "log", on: false });
    };
  }

  #listen() {
    const all = [...this.#listeners];
    this.#send({ call: "listen", controls: all.length > 0, pins: all.some(({ pins }) => pins) });
  }

  #ask(request: object) {
    this.failed = "";
    this.#send(request);
  }

  #send(request: object) {
    if (this.#socket?.readyState === WebSocket.OPEN) this.#socket.send(JSON.stringify(request));
  }

  #stop() {
    clearTimeout(this.#again);
    const socket = this.#socket;
    this.#socket = null;
    socket?.close();
    this.live = null;
  }

  async #open() {
    this.#stop();
    let status = 0;
    try {
      ({ status } = await fetch("/api/session"));
    } catch {
      // Not there.
    }
    if (document.hidden) return;
    if (status === 401) {
      this.known = false;
      this.online = true;
      return;
    }
    if (status !== 204) {
      this.#retry();
      return;
    }
    this.known = true;
    const socket = new WebSocket(`${location.origin.replace(/^http/, "ws")}/api/live`);
    this.#socket = socket;
    socket.onopen = () => {
      this.online = true;
      this.session++;
      if (this.#listeners.size) this.#listen();
      if (this.#logger) this.#send({ call: "log", on: true });
    };
    socket.onmessage = ({ data }) => this.receive(JSON.parse(data));
    socket.onclose = () => {
      if (this.#socket === socket) this.#retry();
    };
  }

  #retry() {
    this.#stop();
    this.online = false;
    this.#again = setTimeout(() => void this.#open(), AGAIN);
  }

  receive(news: News) {
    if (news.stage) {
      this.over = !news.stage.on && (this.over || !!this.stage?.on);
      this.stage = news.stage;
    }
    if (news.config) {
      // Nothing of a wrong configuration is shown: it would be the last one.
      this.errors = "errors" in news.config ? news.config.errors : [];
      this.config = "errors" in news.config ? null : news.config;
    }
    if (news.engine) this.engine = news.engine;
    if (news.load) this.load = news.load;
    if (news.ports !== undefined) this.ports = news.ports;
    for (const heard of news.heard ?? []) {
      for (const { hear } of [...this.#listeners]) hear(heard);
    }
    if (news.log) this.#logger?.(news.log);
    if (news.trial?.id === this.#tried) this.trial = news.trial;
    if (news.sound?.id === this.#tried) this.hear(news.sound.played);
    if (news.failed) this.failed = news.failed;
    if (news.live !== undefined) {
      const [last, now] = [this.live, news.live];
      if (last && now) {
        for (const [name, value] of Object.entries(now.values)) {
          if (value !== last.values[name]) this.moved.add(name);
        }
        for (const [name, count] of Object.entries(now.messages)) {
          if (count !== last.messages[name]) this.heard.add(name);
        }
      }
      this.live = now;
    }
  }
}
