// Autosave. A change is kept in the browser a moment after it, and sent to the Pi a little later.

import { kept } from "./kept.js";

const SEND_AFTER = 2000;
const TRY_AGAIN_AFTER = 3000;
/** The longest wait between tries while the Pi keeps failing to save. */
const LONGEST_WAIT = 60000;
/** What the Pi says of blocks that it won't take until they change, so trying again can't help. */
export const NEEDS_CHANGE = ["project_too_big"];
const key = (id) => `unsent:${id}`;

/** Changes that a page couldn't send before it closed. `null` if there are none. */
export function unsent(id, storage = kept) {
  const found = storage.json(key(id));
  return found && typeof found.revision === "number" && found.workspace ? found : null;
}

const same = (one, other) => JSON.stringify(one) === JSON.stringify(other);

/**
 * What to send of the changes a closed page left, when the Pi has `workspace` at `revision`.
 * `null` if the Pi has them already.
 */
export function leftToSend(left, revision, workspace) {
  if (left.revision !== revision) {
    // The page closed before it heard that its last save arrived.
    if (same(left.workspace, workspace)) return null;
    // That save arrived, and a change was made after it. Nothing else has changed the blocks.
    if (left.sent && left.revision + 1 === revision && same(left.sent, workspace)) {
      return { revision, workspace: left.workspace };
    }
  }
  // If something else changed the blocks, the Pi refuses these and keeps them as a checkpoint.
  return { revision: left.revision, workspace: left.workspace };
}

/** Forgets changes that the Pi has by now. */
export const forget = (id, storage = kept) => storage.remove(key(id));

/** Calls `action` after `wait` milliseconds. Gives a function that cancels it. */
function startTimer(action, wait) {
  const timer = setTimeout(action, wait);
  return () => clearTimeout(timer);
}

/** Saves one project's blocks. */
export class Saver {
  #id;
  #revision;
  #send;
  #show;
  #lost;
  #storage;
  #startTimer;
  #cancelTimer = () => {};
  /** How many tries in a row the Pi failed, other than for being out of reach. */
  #failures = 0;
  #latest = null;
  #sending = null;
  #onWay = null;
  /** Blocks that were sent with no answer back, so the Pi may or may not have them. */
  #unsure = null;
  #closed = false;

  /**
   * `send(revision, workspace)` gives the new revision. `show(state, error)` gets "saved",
   * "saving", or "offline" or "failed" with the error. `lost(error)` is called when this page may
   * no longer save. `timer(action, wait)` is how it waits, and gives a function that cancels it.
   */
  constructor({ id, revision, send, show, lost, storage = kept, timer = startTimer }) {
    this.#id = id;
    this.#revision = revision;
    this.#send = send;
    this.#show = show;
    this.#lost = lost;
    this.#storage = storage;
    this.#startTimer = timer;
    show("saved");
  }

  get revision() {
    return this.#revision;
  }

  get waiting() {
    return this.#latest !== null || this.#unsure !== null || this.#sending !== null;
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
    this.#cancelTimer();
    while (this.waiting && !this.#closed) {
      await (this.#sending ?? this.#start());
    }
  }

  /** Stops saving, for when another project opens. Unsent changes stay in the browser. */
  close() {
    this.#closed = true;
    this.#cancelTimer();
  }

  #later(wait) {
    this.#cancelTimer();
    this.#cancelTimer = this.#startTimer(() => {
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
    // A save with no answer may have arrived. It goes again just as it was, before any change made
    // since: the Pi answers blocks it already has with the revision it is at now. A newer change
    // sent from the old revision would be refused, as if another page had changed the project.
    const workspace = this.#unsure ?? this.#latest;
    if (this.#unsure === null) this.#latest = null;
    this.#onWay = workspace;
    try {
      this.#revision = await this.#send(this.#revision, workspace);
      this.#onWay = null;
      this.#unsure = null;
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
      if (NEEDS_CHANGE.includes(error.code)) {
        // The Pi answered, so it hasn't got these blocks. They wait for a change, which goes in
        // their place, or for ZONK!, which sends them again and shows why it can't.
        this.#onWay = null;
        this.#unsure = null;
        this.#latest ??= workspace;
        this.#keep(this.#latest);
        this.#show("failed", error);
        throw error;
      }
      this.#unsure = workspace;
      if (error.code === "offline") {
        this.#show("offline", error);
        this.#later(TRY_AGAIN_AFTER);
      } else {
        // Something went wrong on the Pi. Trying again may help, but not every few seconds.
        this.#show("failed", error);
        this.#later(Math.min(TRY_AGAIN_AFTER * 2 ** this.#failures, LONGEST_WAIT));
        this.#failures += 1;
      }
      throw error;
    }
    this.#failures = 0;
    if (this.#latest === null) {
      forget(this.#id, this.#storage);
      if (!this.#closed) this.#show("saved");
    } else {
      this.#keep(this.#latest);
    }
  }

  #keep(workspace) {
    try {
      // While a save is on its way, the Pi may have its blocks before this page hears so.
      const sent = this.#onWay ?? undefined;
      this.#storage.setJson(key(this.#id), { revision: this.#revision, workspace, sent });
    } catch {
      // The browser has no room. The Pi still gets the blocks in two seconds.
    }
  }
}
