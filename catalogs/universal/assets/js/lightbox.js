// The lightbox, for a gallery's pictures and a figure's picture. Without
// this script each is a link to its picture, so nothing is lost when it does
// not load. One <dialog> serves the page; the browser gives it focus
// trapping and Escape to close, and focus goes back to the picture after.
// baseof.html loads it with the gallery's and the figure's scripts.
(() => {
  if (window.rubricLightbox) return;
  window.rubricLightbox = true;
  let dialog, img, caption, count, opener, items = [], index = 0;

  const build = () => {
    dialog = document.createElement("dialog");
    dialog.className = "rubric-lightbox";
    dialog.setAttribute("aria-label", "Picture");
    dialog.innerHTML =
      '<figure><img alt=""><figcaption></figcaption></figure>' +
      '<p class="count" aria-live="polite"></p>' +
      '<button class="prev" type="button" aria-label="Previous picture">\u2039</button>' +
      '<button class="next" type="button" aria-label="Next picture">\u203a</button>' +
      '<button class="close" type="button" aria-label="Close" autofocus>\u00d7</button>';
    img = dialog.querySelector("img");
    caption = dialog.querySelector("figcaption");
    count = dialog.querySelector(".count");
    dialog.querySelector(".prev").addEventListener("click", () => show(index - 1));
    dialog.querySelector(".next").addEventListener("click", () => show(index + 1));
    dialog.querySelector(".close").addEventListener("click", () => dialog.close());
    // A click on the dark ground, not the picture or a button, closes it.
    dialog.addEventListener("click", (e) => { if (e.target === dialog || e.target.tagName === "FIGURE") dialog.close(); });
    dialog.addEventListener("keydown", (e) => {
      if (e.key === "ArrowLeft") show(index - 1);
      else if (e.key === "ArrowRight") show(index + 1);
    });
    // Not every browser gives focus back on its own; the picture opened
    // takes it again, unless it has left the page meanwhile.
    dialog.addEventListener("close", () => {
      if (opener?.isConnected) opener.focus({ preventScroll: true });
      opener = undefined;
    });
    // A horizontal swipe moves between pictures.
    let startX = null;
    dialog.addEventListener("pointerdown", (e) => { startX = e.clientX; });
    dialog.addEventListener("pointerup", (e) => {
      if (startX === null) return;
      const dx = e.clientX - startX;
      startX = null;
      if (Math.abs(dx) > 50) show(index + (dx < 0 ? 1 : -1));
    });
    document.body.append(dialog);
  };

  // A figure's caption is its own paragraph; a gallery's is the alt text.
  const words = (a) => {
    const own = a.closest(".part-figure")?.querySelector(":scope > p:not(:has(img))");
    return own?.textContent.trim() || a.querySelector("img")?.alt || "";
  };

  const show = (i) => {
    index = (i + items.length) % items.length;
    const a = items[index];
    const swap = () => {
      img.src = a.href;
      img.alt = a.querySelector("img")?.alt ?? "";
      caption.textContent = words(a);
      count.textContent = `${index + 1} of ${items.length}`;
      dialog.classList.remove("changing");
    };
    if (dialog.open && dialog.classList.contains("motion-subtle")) {
      dialog.classList.add("changing");
      setTimeout(swap, 140);
    } else swap();
    // Fetch the next picture early, so moving on is instant.
    if (items.length > 1) new Image().src = items[(index + 1) % items.length].href;
  };

  // Caught on the way down, so the live preview's own handling of a link
  // (following it, or the writing under it) never sees this click.
  document.addEventListener("click", (e) => {
    const a = e.target.closest?.(".part-gallery a, a.part-figure-zoom");
    if (!a || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    if (!dialog) build();
    const gallery = a.closest(".part-gallery");
    items = gallery ? [...gallery.querySelectorAll("a")] : [a];
    dialog.classList.toggle("motion-subtle", (gallery?.dataset.motion ?? "subtle") === "subtle");
    dialog.classList.toggle("single", items.length < 2);
    show(items.indexOf(a));
    if (!dialog.open) {
      opener = a;
      dialog.showModal();
    }
  }, { capture: true });
})();
