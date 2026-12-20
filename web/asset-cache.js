// Ограничиваем число соединений с локальным сервером. Оставляем свободные
// соединения для сохранения заметок, обновлений и /api/window в Edge.
(() => {
  const waiting = new Set();
  const active = new Map();
  const maxNetwork = 3;
  const selector = "img[data-asset]";
  const mainPhoto = "#postView[open] .photo-main img";
  function load(image, source, local) {
    waiting.delete(image);
    observer.unobserve(image);
    function done() {
      clearTimeout(timeout);
      image.removeEventListener("load", done);
      image.removeEventListener("error", done);
      active.delete(image);
      pump();
    }
    const timeout = setTimeout(done, 18000);
    active.set(image, {source, local, done});
    image.addEventListener("load", done);
    image.addEventListener("error", done);
    image.loading = "eager";
    image.src = image.dataset.asset;
  }

  function pump() {
    if (document.hidden || !waiting.size) return;
    const modal = document.querySelector("dialog[open]");
    const main = modal && document.querySelector(mainPhoto);
    const selected = main && !main.complete && main.getAttribute("src");
    const cached = url => typeof photoRigs !== "undefined" && photoRigs.cached?.(url);
    // В браузере сохраняем место для /api/window и запросов интерфейса.
    // Четвёртое соединение можно использовать только для фото из кэша.
    while (active.size < maxNetwork + 1 && waiting.size) {
      const sources = [...active.values()].filter(item => !item.local).map(item => item.source);
      let next = null, priority = -1;
      for (const image of waiting) {
        if (!image.isConnected || image.hasAttribute("src")) {
          waiting.delete(image);
          continue;
        }
        const gallery = image.hasAttribute("data-gallery-photo");
        if ((modal || gallery) && !image.closest("dialog[open]")) continue;
        const {asset, photoSource} = image.dataset;
        const local = photoSource && cached(asset);
        if (!local && sources.length >= maxNetwork) continue;
        // Выбранный кадр запрашивает и основное фото. Edge объединяет одинаковые
        // адреса. Соседние миниатюры могут загружаться одновременно с ним.
        const rank = selected === asset ? 4 : local ? 3 :
          photoSource && !sources.includes(photoSource) ? 2 : 1;
        if (rank > priority) {
          priority = rank;
          next = {image, source: photoSource, local};
        }
      }
      if (!next) break;
      load(next.image, next.source, next.local);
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
      if (image.hasAttribute("data-gallery-photo")) waiting.add(image);
      else observer.observe(image);
    }
    else {
      waiting.delete(image);
      observer.unobserve(image);
      // Снятый с экрана элемент может уже не прислать load/error.
      if (!image.isConnected) active.get(image)?.done();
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
    pump();
  }).observe(document.body, { childList: true, subtree: true });
  visit(document.body);
  pump();
})();
