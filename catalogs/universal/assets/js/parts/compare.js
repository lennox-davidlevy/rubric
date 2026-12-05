// compare: lays the after picture over the before one and shows as much of
// it as the slider says. The slider is a range input over the pictures, so
// the arrow keys, Home and End, a press anywhere and a drag all move it.
// Without the script the two pictures sit side by side.
// Runs again on "rubric:drawn", when the live preview puts new parts in the
// page without reloading it.
const heard = new WeakSet();
const slide = () => document.querySelectorAll(".part-compare-frame").forEach((frame) => {
  const range = frame.querySelector(".part-compare-range");
  if (!range) return;
  const set = () => frame.style.setProperty("--at", `${range.value}%`);
  if (!heard.has(range)) {
    heard.add(range);
    range.addEventListener("input", set);
  }
  range.hidden = false;
  frame.classList.add("is-sliding");
  set();
});
slide();
document.addEventListener("rubric:drawn", slide);
