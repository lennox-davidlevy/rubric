// gallery: a slideshow's arrows. Its pictures open in the lightbox
// (js/lightbox.js), which baseof.html loads with it.
// A slideshow: arrows to move one picture at a time; swiping and the
// trackpad already do, since the row scrolls and snaps.
// Runs again on "rubric:drawn", when the live preview puts new parts in the
// page without reloading it; anything set up once is marked and skipped.
const slideshows = () => document.querySelectorAll(".part-gallery.layout-slideshow:not([data-ready])").forEach((gallery) => {
  gallery.dataset.ready = "";
  const row = gallery.querySelector("ul");
  if (!row || row.children.length < 2) return;
  const arrows = document.createElement("div");
  arrows.className = "part-gallery-arrows";
  for (const [label, dir, glyph] of [["Previous picture", -1, "\u2039"], ["Next picture", 1, "\u203a"]]) {
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("aria-label", label);
    b.textContent = glyph;
    const still = gallery.dataset.motion === "none" || matchMedia("(prefers-reduced-motion: reduce)").matches;
    b.addEventListener("click", () => row.scrollBy({ left: dir * row.clientWidth, behavior: still ? "auto" : "smooth" }));
    arrows.append(b);
  }
  gallery.append(arrows);
});
slideshows();
document.addEventListener("rubric:drawn", slideshows);
