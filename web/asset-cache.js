// Ограничиваем число соединений с локальным сервером. Оставляем свободные
// соединения для сохранения заметок, обновлений и /api/window в Edge.
(() => {
  const waiting = new Set();
  const busy = new Set();
  let loading = 0;
  const selector = "img[data-asset]";
  const mainPhoto = "#postView[open] .photo-main img";
  function pump() {
    if (document.hidden || !waiting.size) return;
    const modal = document.querySelector("dialog[open]");
    const main = modal && document.querySelector(mainPhoto);
    const selected = main && !main.complete && main.getAttribute("src");
    for (const image of waiting) {
      if (loading >= 3) break;
      // Пока открыт пост, приостанавливаем загрузку ленты под галереей.
      if ((modal || image.hasAttribute("data-gallery-photo")) && !image.closest("dialog[open]")) continue;
      // Сервер получает снимки одного сайта по очереди. Не занимаем все
      // соединения ожиданием ФармТрофа, когда RF4Map уже может ответить.
      const { asset, photoSource } = image.dataset;
      const cached = photoSource && typeof photoRigs !== "undefined" && photoRigs.cached?.(asset);
      const source = cached ? null : photoSource;
      // Полноразмерное фото уже запросила сама галерея. При переходе
      // к снасти это может быть последний кадр, а не первый в ленте.
      if (selected && source && asset !== selected && image.hasAttribute("data-gallery-photo")) continue;
      if (source && busy.has(source)) continue;
      waiting.delete(image);
      if (!image.isConnected || image.hasAttribute("src")) continue;
      observer.unobserve(image);
      if (source) busy.add(source);
      loading++;
      function done() {
        clearTimeout(timeout);
        image.removeEventListener("load", done);
        image.removeEventListener("error", done);
        if (source) busy.delete(source);
        loading--;
        pump();
      }
      const timeout = setTimeout(done, 18000);
      image.addEventListener("load", done);
      image.addEventListener("error", done);
      image.loading = "eager";
      image.src = asset;
    }
  }
  document.addEventListener("visibilitychange", pump);
  document.addEventListener("close", pump, true);
  for (const type of ["load", "error"]) document.addEventListener(type, event => {
    if (event.target.matches?.(mainPhoto)) pump();
  }, true);
  const observer = new IntersectionObserver(entries => {
    for (const { target, isIntersecting, intersectionRatio } of entries) {
      if (isIntersecting && (!target.dataset.photoSource || intersectionRatio > 0)) waiting.add(target);
      else waiting.delete(target);
    }
    pump();
  }, { threshold: 0.001 });

  function track(image) {
    if (image.isConnected && !image.hasAttribute("src")) {
      // В открытой галерее нужны и миниатюры за краем ленты. Они делят
      // очередь с обложками постов, чтобы не задерживать локальные API.
      if (image.hasAttribute("data-gallery-photo")) {
        waiting.add(image);
        pump();
      } else observer.observe(image);
    }
    else {
      waiting.delete(image);
      observer.unobserve(image);
    }
  }
  function visit(node) {
    if (node.nodeType !== Node.ELEMENT_NODE) return;
    if (node.matches(selector)) track(node);
    else node.querySelectorAll(selector).forEach(track);
  }
  new MutationObserver(records => {
    for (const record of records) {
      record.removedNodes.forEach(visit);
      record.addedNodes.forEach(visit);
    }
  }).observe(document.body, { childList: true, subtree: true });
  visit(document.body);
})();
