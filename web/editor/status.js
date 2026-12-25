// The status page: everything that runs on this Pi, and anything a teacher should fix.

import { get, post } from "./api.js";
import { Live } from "./live.js";
import { button, make } from "./page.js";

const at = (id) => document.getElementById(id);

const hello = await get("/api/hello");
// The editor page asks for the class code.
if (!hello.logged_in) location.replace("/");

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

let shown = "";
new Live({
  lost: () => {
    at("lost").textContent = "I can't reach the Pi. I'll keep trying.";
  },
  outdated: () => {
    at("lost").textContent = "Zonk on the Pi has changed since this page opened. Refresh the page to keep going.";
  },
}).on("seen", ({ running }) => {
  at("lost").textContent = "";
  const text = JSON.stringify(running);
  if (text === shown) return;
  shown = text;
  at("stop-all").disabled = running.length === 0;
  at("running").replaceChildren(...running.map(({ run, name, phase, uses }) =>
    make("li", {},
      make("span", { class: "item" },
        make("strong", {}, name),
        make("small", {}, phase === "keeping_on" ? "Keeping things on until you stop it" : "Running"),
        make("small", {}, uses.length === 0
          ? "Uses no sockets"
          : `Uses ${uses.map(({ socket, module }) => `${module} on ${socket}`).join(", ")}`)),
      button("Stop", () => post(`/api/runs/${run}/stop`), "z-stop"))));
  if (running.length === 0) at("running").append(make("li", {}, "Nothing is running."));
});
at("stop-all").addEventListener("click", () => post("/api/stop-everything"));
