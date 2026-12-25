// The live connection: what is running on the Pi right now.

import { page } from "./api.js";

const PING_EVERY = 3000;
/** The Pi says something at least every 3 seconds, so this much silence means it's gone. */
const SILENT = 8000;

/** The version of the live messages this page knows. */
export const VERSION = 1;

/**
 * Keeps a connection to the Pi. Each message says its kind, and goes to whoever asked for that
 * kind with `on`. `lost` is called when the connection breaks, and `outdated` when the Pi's
 * messages have a version this page doesn't know; nothing is handed out after that.
 */
export class Live {
  #socket = null;
  #project = null;
  #heard = 0;
  #handlers = new Map();
  #lost;
  #outdated;
  #stale = false;

  constructor({ lost = () => {}, outdated = () => {} } = {}) {
    this.#lost = lost;
    this.#outdated = outdated;
    this.#connect();
    setInterval(() => this.#check(), PING_EVERY);
  }

  /** Calls `handler` with each message of this kind, after the ones added before it. */
  on(kind, handler) {
    this.#handlers.set(kind, [...(this.#handlers.get(kind) ?? []), handler]);
    return this;
  }

  #hear(message) {
    if (this.#stale) return;
    if (message.version !== undefined && message.version !== VERSION) {
      this.#stale = true;
      this.#outdated();
      return;
    }
    // A kind nobody asked for, such as one from a newer Pi, is left alone.
    for (const handler of this.#handlers.get(message.kind) ?? []) handler(message);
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
      this.#hear(JSON.parse(data));
    };
    socket.onclose = () => {
      if (this.#socket === socket) this.#drop();
    };
  }

  #ping() {
    if (this.#socket?.readyState === WebSocket.OPEN) {
      this.#socket.send(JSON.stringify({ kind: "watching", project: this.#project }));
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
