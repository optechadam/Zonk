// Talks to the Pi.

/** Names this page, so the Pi knows which page may change a project. */
export const page = crypto.getRandomValues(new Uint32Array(4)).join("-");

/** A request that didn't work. `message` is ready to show to a kid. */
export class Refused extends Error {
  constructor({ code, message, block = null, holder = null }) {
    super(message);
    this.code = code;
    this.block = block;
    this.holder = holder;
  }
}

const offline = () => new Refused({
  code: "offline",
  message: "I can't reach the Pi. Is it on, and is this computer on the same network?",
});

/** Asks the Pi for something. Throws `Refused` if it says no or can't be reached. */
export async function ask(method, path, body) {
  let reply;
  try {
    reply = await fetch(path, {
      method,
      // So the Pi's log can say which page started or stopped a run.
      headers: { "x-zonk-page": page },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(15000),
    });
  } catch {
    throw offline();
  }
  let answer;
  try {
    answer = await reply.json();
  } catch {
    throw offline();
  }
  if (!reply.ok) {
    if (answer.code === "not_logged_in") location.reload();
    throw new Refused(answer);
  }
  return answer;
}

export const get = (path) => ask("GET", path);
export const post = (path, body = {}) => ask("POST", path, body);

/** The address of one project, and what is under it. */
export const project = (id, rest = "") => `/api/projects/${encodeURIComponent(id)}${rest}`;
