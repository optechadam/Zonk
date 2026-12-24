// What the page keeps in this browser: panel sizes and choices, breakpoints, the copied blocks,
// and changes not sent to the Pi yet. Every key starts with "zonk:". Some used to start with
// "zonk-": one kept that way is moved to its new key the first time it is read, so nothing that
// was chosen before is lost.

const PREFIX = "zonk:";
const OLD_PREFIX = "zonk-";

/** Keeps strings in a Storage, such as localStorage, each under a name. */
export class Kept {
  #storage;

  constructor(storage) {
    this.#storage = storage;
  }

  /** What is kept under `name`, or null. */
  get(name) {
    const found = this.#storage.getItem(PREFIX + name);
    if (found !== null) return found;
    const old = this.#storage.getItem(OLD_PREFIX + name);
    if (old !== null) this.set(name, old);
    return old;
  }

  set(name, value) {
    this.#storage.setItem(PREFIX + name, String(value));
    this.#storage.removeItem(OLD_PREFIX + name);
  }

  remove(name) {
    this.#storage.removeItem(PREFIX + name);
    this.#storage.removeItem(OLD_PREFIX + name);
  }

  /** What is kept under `name` as JSON, or null if there is nothing that reads. */
  json(name) {
    try {
      return JSON.parse(this.get(name));
    } catch {
      return null;
    }
  }

  setJson(name, value) {
    this.set(name, JSON.stringify(value));
  }
}

/** What this page keeps in this browser. */
export const kept = new Kept(localStorage);
