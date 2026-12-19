// The lessons on a page of their own, opened from the panel beside the blocks. The address says
// which lesson is open, so the browser's Back button goes to the one before.

import { get } from "./api.js";
import { make } from "./page.js";
import { LessonView } from "./lessons.js";

const place = document.querySelector("#lessons");
const slugHere = () => decodeURIComponent(location.hash.slice(1)) || null;

const view = new LessonView(place, {
  moved: (slug) => {
    const title = slug ? place.querySelector(".lesson-title")?.textContent : null;
    document.title = title ? `${title} - Zonk lessons` : "Lessons - Zonk";
    if (slug !== slugHere()) history.pushState(null, "", slug ? `#${slug}` : location.pathname);
  },
});

const hello = await get("/api/hello");
if (hello.logged_in) {
  addEventListener("popstate", () => view.show(slugHere()));
  await view.show(slugHere());
} else {
  place.replaceChildren(make("p", {}, "Open Zonk and type the class code first. Then the lessons open here."),
    make("a", { class: "z-btn z-stop", href: "/" }, "Open Zonk"));
}
