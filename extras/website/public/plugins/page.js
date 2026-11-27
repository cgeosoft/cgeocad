/**
 * Behavior of the plugins page: the release version in the footer, the
 * data-since marks, the scroll reveal and the lightbox. It uses the same
 * release cache as script.js, so one page visit makes one API call.
 */
(function () {
  "use strict";

  const REPO = "cgeosoft/cgeocad";
  const CACHE_KEY = "cgeocad_release_v1";
  const CACHE_MS = 10 * 60 * 1000;
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const $$ = (sel) => Array.from(document.querySelectorAll(sel));

  function compare(a, b) {
    const x = a.split(".").map(Number), y = b.split(".").map(Number);
    for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) - (y[i] || 0);
    return 0;
  }

  function show(version) {
    $$(".footer-version").forEach((n) => { n.textContent = `v${version}`; });
    // Marks that name a coming feature go away when the release has it.
    $$("[data-since]").forEach((n) => { n.hidden = compare(version, n.dataset.since) >= 0; });
  }

  async function loadRelease() {
    try {
      const cached = JSON.parse(localStorage.getItem(CACHE_KEY) || "null");
      if (cached && Date.now() - cached.at < CACHE_MS && cached.release) return show(cached.release.version);
    } catch (err) { /* Storage can be blocked. */ }
    try {
      const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { headers: { Accept: "application/vnd.github+json" } });
      if (!res.ok) return;
      const data = await res.json();
      const version = String(data.tag_name || "").replace(/^v/, "");
      if (version) show(version);
    } catch (err) { /* The page works without the version. */ }
  }

  function reveal() {
    const items = $$(".reveal");
    if (reduced || !("IntersectionObserver" in window)) {
      items.forEach((n) => n.classList.add("is-in"));
      return;
    }
    const seen = new IntersectionObserver((entries) => {
      entries.forEach((e) => {
        if (!e.isIntersecting) return;
        e.target.classList.add("is-in");
        seen.unobserve(e.target);
      });
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.05 });
    items.forEach((n) => {
      const siblings = Array.from(n.parentElement.children).filter((c) => c.classList.contains("reveal"));
      n.style.setProperty("--delay", `${Math.min(siblings.indexOf(n), 5) * 60}ms`);
      seen.observe(n);
    });
  }

  function lightbox() {
    const box = document.querySelector(".lightbox");
    if (!box) return;
    const img = box.querySelector("img");
    let last = 0;
    $$("[data-zoom]").forEach((b) => b.addEventListener("click", async () => {
      const id = ++last;
      img.src = b.dataset.zoom;
      img.alt = b.querySelector("img").alt;
      // Open only when the image is ready, so the box never shows an empty frame.
      try {
        await img.decode();
      } catch (err) {
        console.warn("Image did not load:", b.dataset.zoom, err);
        return;
      }
      if (id === last && !box.open) box.showModal();
    }));
    box.addEventListener("click", () => box.close());
  }

  loadRelease();
  reveal();
  lightbox();
})();
