"use strict";

// Увеличиваем уже загруженный снимок. Исходная рамка всегда остаётся заполненной.
function createPhotoZoom(lightbox, step) {
  const image = lightbox.querySelector(".lb-img");
  let scale = 1, x = 0, y = 0, drag = null, moved = false;

  function pan(left, top) {
    const clamp = (value, size) => {
      const limit = size * (scale - 1) / 2;
      return Math.max(-limit, Math.min(value, limit));
    };
    x = clamp(left, image.clientWidth);
    y = clamp(top, image.clientHeight);
    image.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
  }

  function reset() {
    drag = null;
    if (scale === 1) return false;
    scale = 1;
    x = y = 0;
    image.style.transform = "";
    image.setAttribute("aria-pressed", "false");
    image.title = "Клик или Ctrl + колесо для увеличения";
    return true;
  }

  function zoom(next, point) {
    if (!image.complete || !image.naturalWidth || next === scale) return;
    if (next <= 1) return reset();
    // После изменения масштаба та же деталь должна остаться под указателем.
    const box = image.getBoundingClientRect();
    const dx = point ? point.clientX - box.left - box.width / 2 : 0;
    const dy = point ? point.clientY - box.top - box.height / 2 : 0;
    const ratio = next / scale;
    scale = next;
    pan(x + dx * (1 - ratio), y + dy * (1 - ratio));
    image.setAttribute("aria-pressed", "true");
    image.title = "Перетащите снимок или нажмите, чтобы увидеть его целиком";
  }

  lightbox.addEventListener("close", reset);
  window.addEventListener("resize", () => { if (scale > 1) pan(x, y); });
  lightbox.addEventListener("click", e => {
    const nav = e.target.closest("[data-lb]");
    if (nav) return step(+nav.dataset.lb);
    if (e.target !== image) return lightbox.close();
    if (moved) { moved = false; return; }
    zoom(scale > 1 ? 1 : 2, e);
  });
  image.addEventListener("keydown", e => {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    if (!e.repeat) zoom(scale > 1 ? 1 : 2);
  });
  lightbox.addEventListener("wheel", e => {
    e.preventDefault();
    if (!e.deltaY || drag) return;
    if (e.ctrlKey) zoom(Math.min(5, scale * (e.deltaY < 0 ? 1.25 : 0.8)), e);
    else if (scale === 1) step(Math.sign(e.deltaY));
    else pan(x, y - (e.deltaMode ? Math.sign(e.deltaY) * 80 : e.deltaY));
  }, {passive: false});

  image.addEventListener("pointerdown", e => {
    if (!e.isPrimary || e.button !== 0) return;
    moved = false;
    drag = {id: e.pointerId, startX: e.clientX, startY: e.clientY, x, y};
    if (e.isTrusted) image.setPointerCapture(e.pointerId);
  });
  image.addEventListener("pointermove", e => {
    if (drag?.id !== e.pointerId) return;
    const dx = e.clientX - drag.startX, dy = e.clientY - drag.startY;
    if (Math.hypot(dx, dy) > 5) moved = true;
    if (moved && scale > 1) pan(drag.x + dx, drag.y + dy);
  });
  image.addEventListener("pointerup", e => {
    if (drag?.id !== e.pointerId) return;
    const dx = e.clientX - drag.startX;
    drag = null;
    if (e.pointerType === "touch" && scale === 1 && Math.abs(dx) > 50) {
      moved = true;
      step(-Math.sign(dx));
    }
  });
  function cancel(e) {
    if (drag?.id === e.pointerId) drag = null;
  }
  image.addEventListener("lostpointercapture", cancel);
  image.addEventListener("pointercancel", cancel);
  return {reset};
}
