// The status page: everything that runs on this Pi, and anything a teacher should fix.

import { get, post } from "./api.js";
import { Live } from "./live.js";
import { button, make } from "./page.js";

const at = (id) => document.getElementById(id);

/** Whether the live connection can reach the Pi, in words, or nothing when it can. */
let reach = "";
/** Why the Pi didn't stop something it was asked to, until what runs changes. */
let refused = "";
/** Why the page couldn't be filled in, with a button to try again, until it can. */
let unfilled = [];

/** What `#lost` shows now. */
let told = [];

/**
 * Shows in `#lost` everything that went wrong. It is left alone when that hasn't changed, so the
 * live view, which hears from the Pi every few seconds, doesn't take a button away from a finger.
 */
function tell() {
  const parts = [reach, refused, ...unfilled].filter((part) => part !== "");
  if (parts.length === told.length && parts.every((part, index) => part === told[index])) return;
  told = parts;
  at("lost").replaceChildren(...parts.flatMap((part, index) => (index === 0 ? [part] : [" ", part])));
}

/** Asks the Pi what this page shows about it. Throws `Refused` if it can't. */
async function fill() {
  const hello = await get("/api/hello");
  // The editor page asks for the class code.
  if (!hello.logged_in) {
    location.replace("/");
    return;
  }
  at("pi").textContent = hello.name;
  const status = await get("/api/status");
  at("reach").textContent = [
    status.on_network ? "Anyone on the network can open Zonk" : "Only this computer can open Zonk",
    status.class_code ? " with the class code." : ".",
  ].join("");
  at("version").textContent = status.version;
  at("license").textContent = status.license;
  at("source").href = status.source;
  at("problems").replaceChildren(...status.problems.map(({ message, detail }) =>
    make("li", {}, make("span", { class: "item" }, message, make("code", {}, detail)))));
  if (status.problems.length === 0) at("problems").append(make("li", {}, "Nothing needs fixing."));
}

/** Fills the page in, or says why it can't, with a button to try again. */
function open() {
  fill().then(() => {
    unfilled = [];
    tell();
  }, (error) => {
    console.error(error);
    const words = error.code ? error.message : "I couldn't open this page. Refresh it.";
    unfilled = [words, button("Try again", open)];
    tell();
  });
}

/** Asks the Pi to stop something, and says so if it doesn't. */
function stop(path) {
  post(path).then(() => {
    refused = "";
    tell();
  }, (error) => {
    console.error(error);
    refused = error.code ? error.message : "I couldn't stop it. Try again.";
    tell();
  });
}

// The live connection comes first, so the page says whether it can reach the Pi even when the
// rest can't be filled in.
let shown = "";
new Live({
  lost: () => {
    reach = "I can't reach the Pi. I'll keep trying.";
    tell();
  },
  outdated: () => {
    reach = "Zonk on the Pi has changed since this page opened. Refresh the page to keep going.";
    tell();
  },
}).on("seen", ({ running }) => {
  reach = "";
  const text = JSON.stringify(running);
  if (text !== shown) {
    shown = text;
    refused = "";
    at("stop-all").disabled = running.length === 0;
    at("running").replaceChildren(...running.map(({ run, name, phase, uses }) =>
      make("li", {},
        make("span", { class: "item" },
          make("strong", {}, name),
          make("small", {}, phase === "keeping_on" ? "Keeping things on until you stop it" : "Running"),
          make("small", {}, uses.length === 0
            ? "Uses no sockets"
            : `Uses ${uses.map(({ socket, module }) => `${module} on ${socket}`).join(", ")}`)),
        button("Stop", () => stop(`/api/runs/${run}/stop`), "z-stop"))));
    if (running.length === 0) at("running").append(make("li", {}, "Nothing is running."));
  }
  tell();
});
at("stop-all").addEventListener("click", () => stop("/api/stop-everything"));
open();
