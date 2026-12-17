// The live connection: what is running on the Pi right now.

import { page } from "./api.js";

const PING_EVERY = 3000;
/** The Pi says something at least every 3 seconds, so this much silence means it's gone. */
const SILENT = 8000;

/** Keeps a connection to the Pi, and calls `seen` with each update and `lost` when it breaks. */
export class Live {
  #socket = null;
  #project = null;
  #heard = 0;
  #seen;
  #lost;

  constructor(seen, lost) {
    this.#seen = seen;
    this.#lost = lost;
    this.#connect();
    setInterval(() => this.#check(), PING_EVERY);
  }

  /** Says which project this page has open. */
  watch(project) {
    this.#project = project;
    this.#ping();
  }

  #connect() {
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    const socket = new WebSocket(`${scheme}://${location.host}/api/live?page=${page}`);
    this.#socket = socket;
    this.#heard = Date.now();
    socket.onopen = () => this.#ping();
    socket.onmessage = ({ data }) => {
      if (this.#socket !== socket) return;
      this.#heard = Date.now();
      this.#seen(JSON.parse(data));
    };
    socket.onclose = () => {
      if (this.#socket === socket) this.#drop();
    };
  }

  #ping() {
    if (this.#socket?.readyState === WebSocket.OPEN) {
      this.#socket.send(JSON.stringify({ project: this.#project }));
    }
  }

  #check() {
    if (this.#socket === null) this.#connect();
    else if (Date.now() - this.#heard > SILENT) this.#drop();
    else this.#ping();
  }

  #drop() {
    const socket = this.#socket;
    this.#socket = null;
    socket?.close();
    this.#lost();
  }
}
