"use strict";

// Меняем размер самого img, чтобы браузер заново рисовал оригинал на каждом
// масштабе. Никаких промежуточных миниатюр или повторного кодирования.
function createPhotoZoom(lightbox, step) {
  const image = lightbox.querySelector(".lb-img");
  const nativeButton = lightbox.querySelector(".lb-native");
  let scale = 1, x = 0, y = 0, drag = null, moved = false;
  let fit = null, native = false, origin = null;

  function render() {
    const dpr = window.devicePixelRatio || 1;
    const width = native ? image.naturalWidth / dpr : fit.width * scale;
    const height = native ? image.naturalHeight / dpr : fit.height * scale;
    image.style.width = width + "px";
    image.style.height = height + "px";
    image.setAttribute("aria-pressed", "true");
    // innerWidth округляется в CSS-пикселях. Рамка даёт точное положение
    // после раскладки, включая дробный остаток при 125% и 150%.
    image.style.transform = "";
    origin = native ? image.getBoundingClientRect() : null;
    nativeButton.setAttribute("aria-pressed", String(native));
    image.title = "Перетащите снимок или нажмите, чтобы увидеть его целиком";
  }

  function pan(left, top) {
    const clamp = (value, size, base) => {
      const limit = Math.max(0, (size - base) / 2);
      return Math.max(-limit, Math.min(value, limit));
    };
    const width = parseFloat(image.style.width), height = parseFloat(image.style.height);
    x = clamp(left, width, fit.width);
    y = clamp(top, height, fit.height);
    if (native) {
      // Привязываем верхний левый угол к физическому пикселю, в том числе
      // для нечётных размеров снимка и дробного масштаба Windows.
      const dpr = window.devicePixelRatio || 1;
      const align = (n, offset) => Math.round((offset + n) * dpr) / dpr - offset;
      x = align(x, origin.left);
      y = align(y, origin.top);
    }
    image.style.transform = `translate(${x}px, ${y}px)`;
  }

  function reset() {
    drag = null;
    if (!fit) return false;
    fit = null;
    native = false;
    nativeButton.setAttribute("aria-pressed", "false");
    scale = 1;
    x = y = 0;
    image.style.width = image.style.height = "";
    image.style.transform = "";
    image.setAttribute("aria-pressed", "false");
    image.title = "Клик или Ctrl + колесо для увеличения";
    return true;
  }

  function zoom(next, point) {
    if (!image.complete || !image.naturalWidth || (next === scale && !native)) return;
    if (next <= 1) return reset();
    // После изменения масштаба та же деталь должна остаться под указателем.
    const box = image.getBoundingClientRect();
    fit ||= box;
    const dx = point ? point.clientX - box.left - box.width / 2 : 0;
    const dy = point ? point.clientY - box.top - box.height / 2 : 0;
    const ratio = next / scale;
    native = false;
    scale = next;
    render();
    pan(x + dx * (1 - ratio), y + dy * (1 - ratio));
  }

  function original() {
    if (native) return reset();
    if (!image.complete || !image.naturalWidth) return;
    fit ||= image.getBoundingClientRect();
    const ratio = image.naturalWidth / (window.devicePixelRatio || 1) / fit.width;
    const factor = ratio / scale;
    native = true;
    scale = ratio;
    render();
    pan(x * factor, y * factor);
  }

  lightbox.addEventListener("close", reset);
  window.addEventListener("resize", () => {
    if (!fit || !lightbox.open) return;
    const old = {x, y, scale, native};
    reset();
    if (old.native) original();
    else zoom(old.scale);
    if (fit) pan(old.x, old.y);
  });
  lightbox.addEventListener("click", e => {
    if (e.target === nativeButton) return original();
    if (e.target.closest(".lb-tools")) return;
    const nav = e.target.closest("[data-lb]");
    if (nav) return step(+nav.dataset.lb);
    if (e.target !== image) return lightbox.close();
    if (moved) { moved = false; return; }
    zoom(fit ? 1 : 2, e);
  });
  image.addEventListener("keydown", e => {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    if (!e.repeat) zoom(fit ? 1 : 2);
  });
  lightbox.addEventListener("wheel", e => {
    e.preventDefault();
    if (!e.deltaY || drag) return;
    if (e.ctrlKey) zoom(Math.min(5, scale * (e.deltaY < 0 ? 1.25 : 0.8)), e);
    else if (!fit) step(Math.sign(e.deltaY));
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
    if (moved && fit) pan(drag.x + dx, drag.y + dy);
  });
  image.addEventListener("pointerup", e => {
    if (drag?.id !== e.pointerId) return;
    const dx = e.clientX - drag.startX;
    drag = null;
    if (e.pointerType === "touch" && !fit && Math.abs(dx) > 50) {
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
