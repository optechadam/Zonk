// Autosave. Every change is kept in the browser at once, and sent to the Pi a little later.

const SEND_AFTER = 2000;
const TRY_AGAIN_AFTER = 3000;
const key = (id) => `zonk:unsent:${id}`;

/** Changes that a page couldn't send before it closed. `null` if there are none. */
export function unsent(id, storage = localStorage) {
  try {
    const found = JSON.parse(storage.getItem(key(id)));
    return found && typeof found.revision === "number" && found.workspace ? found : null;
  } catch {
    return null;
  }
}

/** Forgets changes that the Pi has by now. */
export const forget = (id, storage = localStorage) => storage.removeItem(key(id));

/** Saves one project's blocks. */
export class Saver {
  #id;
  #revision;
  #send;
  #show;
  #lost;
  #storage;
  #latest = null;
  #timer = null;
  #sending = null;
  #closed = false;

  /**
   * `send(revision, workspace)` gives the new revision. `show` gets "saved", "saving" or
   * "offline". `lost(error)` is called when this page may no longer save.
   */
  constructor({ id, revision, send, show, lost, storage = localStorage }) {
    this.#id = id;
    this.#revision = revision;
    this.#send = send;
    this.#show = show;
    this.#lost = lost;
    this.#storage = storage;
    show("saved");
  }

  get revision() {
    return this.#revision;
  }

  get waiting() {
    return this.#latest !== null || this.#sending !== null;
  }

  /** The blocks changed. */
  changed(workspace) {
    if (this.#closed) return;
    this.#latest = workspace;
    this.#keep(workspace);
    this.#show("saving");
    this.#later(SEND_AFTER);
  }

  /** Sends what is left, and waits for it. Throws if it can't be sent. */
  async flush() {
    clearTimeout(this.#timer);
    while (this.waiting && !this.#closed) {
      await (this.#sending ?? this.#start());
    }
  }

  /** Stops saving, for when another project opens. Unsent changes stay in the browser. */
  close() {
    this.#closed = true;
    clearTimeout(this.#timer);
  }

  #later(wait) {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => {
      // Nobody waits for this one, and the state on the page already shows what went wrong.
      this.flush().catch(() => {});
    }, wait);
  }

  #start() {
    this.#sending = this.#sendLatest().finally(() => {
      this.#sending = null;
    });
    return this.#sending;
  }

  async #sendLatest() {
    const workspace = this.#latest;
    this.#latest = null;
    try {
      this.#revision = await this.#send(this.#revision, workspace);
    } catch (error) {
      if (this.#closed) throw error;
      const refused = ["project_changed", "open_elsewhere", "project_missing", "project_newer"];
      if (refused.includes(error.code)) {
        // The Pi kept these blocks as a checkpoint, or there is no project to keep them in.
        this.close();
        forget(this.#id, this.#storage);
        this.#lost(error);
        throw error;
      }
      this.#latest ??= workspace;
      this.#show(error.code === "offline" ? "offline" : "failed", error);
      this.#later(TRY_AGAIN_AFTER);
      throw error;
    }
    if (this.#latest === null) {
      forget(this.#id, this.#storage);
      if (!this.#closed) this.#show("saved");
    } else {
      this.#keep(this.#latest);
    }
  }

  #keep(workspace) {
    try {
      this.#storage.setItem(key(this.#id), JSON.stringify({ revision: this.#revision, workspace }));
    } catch {
      // The browser has no room. The Pi still gets the blocks in two seconds.
    }
  }
}
