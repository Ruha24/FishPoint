"use strict";

function connectBackButton(back) {
  let lastDirect = -Infinity;
  function direct() {
    lastDirect = performance.now();
    back();
  }
  // XButton1 может прийти как кнопка 3, клавиша или команда «Назад» браузера.
  for (const type of ["mousedown", "mouseup", "auxclick"]) {
    document.addEventListener(type, e => {
      if (e.button !== 3) return;
      e.preventDefault();
      if (type === "mouseup") direct();
    }, true);
  }
  document.addEventListener("keydown", e => {
    if (e.key !== "BrowserBack" && !(e.altKey && e.key === "ArrowLeft")) return;
    e.preventDefault();
    if (!e.repeat) direct();
  }, true);

  // В отдельном окне Edge некоторые драйверы вызывают только переход
  // по истории. Достаточно одной записи, независимо от глубины навигации.
  if (history.length !== 1) return;
  let armed = false;
  function arm() {
    if (armed) return;
    armed = true;
    history.replaceState({fishPointBack: true}, "");
    history.pushState(null, "");
  }
  document.addEventListener("pointerdown", arm, {capture: true, once: true});
  document.addEventListener("keydown", arm, {capture: true, once: true});
  window.addEventListener("popstate", e => {
    if (!e.state?.fishPointBack) return;
    const url = postView.open ? "#" + new URLSearchParams({spot: currentPost.s.id, post: currentPost.p.id})
      : drawerFor ? "#spot=" + encodeURIComponent(drawerFor) : location.pathname;
    history.pushState(null, "", url);
    if (performance.now() - lastDirect > 250) back();
  });
}
