// theme-switch: flips the site between light and dark and remembers the
// choice. A light palette's dark is its own dark band; a dark palette's light
// is its twin, and one with no twin draws no switch. The first choice, before
// this runs, comes from a line in the page's head.
// Runs again on "rubric:drawn", when the live preview puts new parts in the
// page without reloading it; anything set up once is marked and skipped.
// The app's sample post flips the page and remembers nothing: each theme
// looked at there opens on its own side.
const root = document.documentElement;
const remembers = !document.querySelector('meta[name="rubric-sample"]');
const show = () => document.querySelectorAll(".part-theme-switch").forEach((b) => b.setAttribute("aria-pressed", String(root.dataset.theme === "dark")));
const switches = () => {
  document.querySelectorAll(".part-theme-switch:not([data-ready])").forEach((button) => {
    button.dataset.ready = "";
    button.addEventListener("click", () => {
      root.dataset.theme = root.dataset.theme === "dark" ? "light" : "dark";
      if (remembers) try { localStorage.setItem("rubric-theme", root.dataset.theme); } catch {}
    });
  });
  show();
};
switches();
document.addEventListener("rubric:drawn", switches);
// Set elsewhere too: the live preview turns the sample to a new theme's side.
new MutationObserver(show).observe(root, { attributes: true, attributeFilter: ["data-theme"] });
