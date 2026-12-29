// Whether the open project runs, as the Pi says, and what the page shows about it. Nothing here
// touches the page, so each rule can be tried on its own: the editor writes what it gives.

const DOING = { running: "Running", paused: "Paused", keeping_on: "Keeping things on" };

const STARTING = "Starting";
const EARLIER = "The Pi is running an earlier version. Press Stop, then ZONK!, to run your newest blocks.";

/** Whether a run, as the Pi sees it, still does something: its scripts run, or it keeps things on. */
const isActive = (live) => ["running", "keeping_on"].includes(live?.phase);

/**
 * The open project, whether ZONK! was pressed and not answered yet, and what the Pi last said.
 * Each event gives what to show now:
 *
 * - `starting`: ZONK! was pressed and the Pi hasn't answered yet
 * - `stop`: ZONK! is Stop, because the project runs, as the Pi says
 * - `tag`: the tag beside ZONK!: "", "starting", or a key of `DOING`
 * - `moving`: Rev runs beside ZONK!
 * - `shown`: Rev stands beside ZONK!, because a project is open
 * - `words`: what the status line says now, or null to leave it as it is
 * - `others`: how many other projects run, as the Pi last said
 * - `earlier`: the Pi runs an earlier version of the blocks than this page has
 * - `active`: the message was about the open project, and it runs
 * - `deleted`: the message says the open project is gone, so it was closed
 */
export class RunningState {
  /** The open project's ID, or null. */
  #id = null;
  /** What the Pi last said about the open project. */
  #seen = null;
  /** ZONK! was pressed and the Pi hasn't answered yet. */
  #starting = false;
  /** What the Pi says the open project is doing: `null`, or a key of `DOING`. */
  #doing = null;
  /** What the status line says. */
  #words = "";
  #others = 0;

  get id() {
    return this.#id;
  }

  get seen() {
    return this.#seen;
  }

  get starting() {
    return this.#starting;
  }

  get doing() {
    return this.#doing;
  }

  /**
   * Whether ZONK! is Stop now: the project runs, as the Pi says. While ZONK! is pressed the page
   * doesn't know the new run yet, so it isn't Stop until then: Stop would stop the run before.
   */
  get canStop() {
    return !this.#starting && this.#doing !== null;
  }

  /** The open project as the Pi sees it in `now`, if that message is about it. */
  mine(now) {
    return this.#id !== null && now.project?.id === this.#id ? now.project : null;
  }

  /**
   * A project was opened. Until the Pi says something about it, nothing is known of its run, so
   * what the project before did doesn't make ZONK! Stop. The same project opened again keeps
   * showing what it does, and what the Pi last said about it, so Stop has the run it stops.
   */
  opened(id) {
    if (id !== this.#id) {
      this.#doing = null;
      this.#seen = null;
    }
    this.#id = id;
    return this.#view();
  }

  /** The open project was closed. */
  closed() {
    this.#id = null;
    this.#doing = null;
    return this.#view();
  }

  /** ZONK! was pressed. */
  pressed() {
    this.#starting = true;
    return this.#view(STARTING);
  }

  /** The Pi answered ZONK!, or couldn't. The status line says what the project does again. */
  answered() {
    this.#starting = false;
    return this.#view(this.#words === STARTING ? (DOING[this.#doing] ?? "") : null);
  }

  /**
   * Without the Pi, nobody knows what runs, so nothing says what the project is doing. The next
   * message from the Pi shows it all again.
   */
  lost() {
    this.#doing = null;
    return this.#view("");
  }

  /**
   * The Pi said what it sees. `waiting` is whether a save of the open project is on its way, so
   * that what runs may be older than the blocks on the page.
   */
  heard(now, { waiting = false } = {}) {
    this.#seen = now;
    const current = now.project;
    this.#others = now.running.filter((other) => other.project !== this.#id).length;
    const others = this.#others;
    let words = others === 0 ? "" : `${others} other ${others === 1 ? "project is" : "projects are"} running`;
    if (this.#id === null || current?.id !== this.#id) {
      const deleted = this.#id !== null && !current && now.asked === this.#id;
      if (deleted) this.#id = null;
      this.#doing = null;
      return { ...this.#view(this.#starting ? STARTING : words), deleted };
    }
    const active = isActive(current.live);
    const paused = Boolean(current.live?.inside?.paused);
    if (active) {
      words = paused ? DOING.paused : DOING[current.live.phase];
    } else if (current.live) {
      words = current.live.ended ?? (current.live.phase === "stopped" ? "Stopped." : "Finished.");
    }
    this.#doing = active ? (paused ? "paused" : current.live.phase) : null;
    const earlier = !this.#starting && active && (current.ran_revision !== current.revision || waiting);
    if (this.#starting) words = STARTING;
    if (earlier) words = EARLIER;
    return { ...this.#view(words), earlier, active };
  }

  /** What to show now. `words` are the status line's new words, or null to leave them. */
  #view(words = null) {
    if (words !== null) this.#words = words;
    return {
      starting: this.#starting,
      stop: this.canStop,
      tag: this.#starting ? "starting" : (this.#doing ?? ""),
      moving: !this.#starting && this.#doing === "running",
      shown: this.#id !== null,
      words,
      others: this.#others,
      earlier: false,
      active: false,
      deleted: false,
    };
  }
}
