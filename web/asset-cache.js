// Ограничиваем число соединений с локальным сервером. Оставляем свободные
// соединения для сохранения заметок, обновлений и /api/window в Edge.
(() => {
  const waiting = new Set();
  let loading = 0;
  const selector = "img[data-asset]";
  function pump() {
    for (const image of waiting) {
      if (loading >= 3) break;
      waiting.delete(image);
      if (!image.isConnected || image.hasAttribute("src")) continue;
      observer.unobserve(image);
      loading++;
      function done() {
        clearTimeout(timeout);
        image.removeEventListener("load", done);
        image.removeEventListener("error", done);
        loading--;
        pump();
      }
      const timeout = setTimeout(done, 18000);
      image.addEventListener("load", done);
      image.addEventListener("error", done);
      image.loading = "eager";
      image.src = image.dataset.asset;
    }
  }
  const observer = new IntersectionObserver(entries => {
    for (const { target, isIntersecting } of entries) {
      if (isIntersecting) waiting.add(target);
      else waiting.delete(target);
    }
    pump();
  }, { rootMargin: "100px" });

  function track(image) {
    if (image.isConnected && !image.hasAttribute("src")) observer.observe(image);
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
