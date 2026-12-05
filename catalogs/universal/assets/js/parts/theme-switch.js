// theme-switch: flips the site between light and dark and remembers the
// choice. A light palette's dark is its own dark band; a dark palette's light
// is its twin, and one with no twin draws no switch. The first choice, before
// this runs, comes from a line in the page's head.
// Runs again on "rubric:drawn", when the live preview puts new parts in the
// page without reloading it; anything set up once is marked and skipped.
const switches = () => document.querySelectorAll(".part-theme-switch:not([data-ready])").forEach((button) => {
  button.dataset.ready = "";
  const root = document.documentElement;
  const show = () => button.setAttribute("aria-pressed", String(root.dataset.theme === "dark"));
  show();
  button.addEventListener("click", () => {
    root.dataset.theme = root.dataset.theme === "dark" ? "light" : "dark";
    try { localStorage.setItem("rubric-theme", root.dataset.theme); } catch {}
    show();
  });
});
switches();
document.addEventListener("rubric:drawn", switches);
