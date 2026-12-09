// Hides WebKitGTK/GStreamer's brief black texture flush when a looping figure
// video seeks back to 0: the still picture stacked underneath fills the gap
// until frame 0 is painted again.
(() => {
  const wire = (v) => {
    if (v.dataset.rubricLoopWired) return;
    const box = v.closest(".part-figure-media");
    if (!box?.querySelector(".part-figure-still")) return;
    v.dataset.rubricLoopWired = "1";
    let timer;
    const hide = () => {
      clearTimeout(timer);
      v.classList.add("is-seeking");
      timer = setTimeout(() => v.classList.remove("is-seeking"), 250);
    };
    const show = () => {
      clearTimeout(timer);
      requestAnimationFrame(() => v.classList.remove("is-seeking"));
    };
    v.addEventListener("seeking", hide);
    v.addEventListener("emptied", hide);
    v.addEventListener("seeked", show);
    v.addEventListener("playing", show);
    v.addEventListener("loadeddata", show);
  };
  const scan = () => document.querySelectorAll("video.part-figure-motion[loop]").forEach(wire);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", scan);
  else scan();
  document.addEventListener("rubric:drawn", scan);
})();
