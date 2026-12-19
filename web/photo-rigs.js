"use strict";

// Одни и те же байты используются для просмотра фото и для распознавания в Windows.
const photoRigs = (() => {
  const local = new Map();
  const ready = new Set();
  let active = null, timer = null, reading = false, later = false;
  const digest = path => typeof path === "string" && path.match(
    /^(?:https:\/\/rr4farmtrof\.com\/media\/recovery|\/media\/(?:spots\/submissions\/final|telegram)\/[0-9a-f]{2})\/([0-9a-f]{64})\.(?:jpg|jpeg|png|webp)$/
  )?.[1];

  function url(path) {
    // При временной ошибке локального API сохраняем очередь и ограничения сервера.
    const key = active !== false && digest(path);
    return key ? "/photos/" + key : null;
  }

  function cached(src) {
    return src.startsWith("/photos/") && ready.has(src.slice(8));
  }

  function best(p, other) {
    if (!local.size) return other;
    for (const path of p.media || []) {
      const kit = local.get(digest(path));
      if (kit) other = chooseRig(p, other, kit);
    }
    return other;
  }

  function schedule() {
    if (!timer) timer = setTimeout(sync, 500);
  }

  async function sync() {
    clearTimeout(timer);
    timer = null;
    if (reading) { later = true; return; }
    reading = true;
    try {
      const headers = active === null ? {"X-FishPoint-Photo-Cache": "1"} : {};
      const r = await fetch("/api/rigs", {cache: "no-store", headers});
      if (!r.ok) return;
      const {rigs, pending, unavailable, cached = []} = await r.json();
      if (!rigs) { active = false; return; }
      for (const key of cached) ready.add(key);
      active = true;
      const added = new Set();
      for (const [key, kit] of Object.entries(rigs)) {
        if (local.has(key)) continue;
        local.set(key, {...kit, photoHash: key});
        added.add(key);
      }
      if (DB && added.size) {
        let changed = false;
        for (const s of DB.spots) for (const p of s.posts) {
          if (!p.media?.some(path => added.has(digest(path)))) continue;
          const previous = openBuild && buildKey(p);
          if (!setPostRig(p, best(p))) continue;
          if (previous && previous === openBuild) openBuild = buildKey(p);
          refreshPostRig(p);
          changed = true;
        }
        if (changed && S.tab === "builds") render(true);
      }
      if (currentPost && postView.open) {
        const status = postView.querySelector("[data-photo-status]");
        const busy = currentPost.p.media.some(path => pending?.includes(digest(path)));
        if (status) {
          status.textContent = unavailable ? "Распознавание фото в Windows недоступно" :
            busy ? "Распознаём снасти на фото…" : "";
          status.hidden = !status.textContent;
        }
      }
      if (pending?.length) schedule();
    } catch { /* Сборки из базы и справочника доступны и без локального OCR. */ }
    finally {
      reading = false;
      if (later) { later = false; schedule(); }
    }
  }

  document.addEventListener("load", e => {
    const src = e.target.tagName === "IMG" && e.target.getAttribute("src");
    if (src && src.startsWith("/photos/")) {
      ready.add(src.slice(8));
      schedule();
    }
  }, true);
  return {url, best, sync, cached};
})();
