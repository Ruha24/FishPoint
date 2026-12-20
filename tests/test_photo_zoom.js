// node --test tests/test_photo_zoom.js
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const load = name => fs.readFileSync(path.join(__dirname, "../web", name), "utf8");
const app = load("app.js");
const gallery = app.slice(app.indexOf("const photoZoom ="), app.indexOf('postView.addEventListener("click"'));

test("«Фото снасти» сразу открывает нужное фото после удаления дубликатов", () => {
  const post = {id: 1, media: ["a", "a", "", "b"]};
  const postView = {showModal() {}};
  const openPost = vm.runInNewContext(app.slice(app.indexOf("function postGallery("),
    app.indexOf("function refreshPostRig(")) + "\nopenPost", {
    DB: {spots: [{id: "lake", posts: [post]}]}, $: name => name === "#postView" ? postView : {},
    img: url => url, esc: value => value, rigPhotoIndex: () => 3, flushNote() {}, postInfo() {},
    postLocation() {}, showPhoto() {}, history: {replaceState() {}}, URLSearchParams,
  });
  openPost("lake", "1", true);
  assert.match(postView.innerHTML, /<img src="b"/);
  assert.match(postView.innerHTML, /data-photo="1" aria-pressed="true"/);
  openPost("lake", "1");
  assert.match(postView.innerHTML, /<img src="a"/);
  assert.match(postView.innerHTML, /data-photo="0" aria-pressed="true"/);
});

function fixture(photos = ["a", "b", "c"]) {
  function node() {
    const listeners = new Map();
    return {
      addEventListener(type, fn) { listeners.set(type, fn); },
      send(type, event = {}) {
        let prevented = false;
        listeners.get(type)({target: this, preventDefault() { prevented = true; }, ...event});
        return prevented;
      },
      closest() { return null; },
    };
  }
  const writes = [], count = {}, window = {...node(),innerWidth:800,innerHeight:600,devicePixelRatio:1},
    currentPost = {photos, index: 0};
  function photo(initial) {
    const attrs = {src: initial};
    return {...node(), style: {}, complete: true, naturalWidth: 1200, naturalHeight:800, clientWidth: 600, clientHeight: 400,
      getAttribute: name => attrs[name],
      setAttribute(name, val) { attrs[name] = val; },
      set src(url) { attrs.src = url; writes.push(url); },
      getBoundingClientRect() {
        const [x, y] = this.style.transform?.match(/-?[\d.]+/g)?.map(Number) || [0, 0];
        const width = parseFloat(this.style.width)||this.clientWidth, height = parseFloat(this.style.height)||this.clientHeight;
        return {left: 400 + x - width / 2, top: 300 + y - height / 2, width, height};
      },
    };
  }
  const image = photo(), main = photo(photos[0]);
  const nav = {closest(key) { return key === "[data-lb]" ? this : null; }, dataset: {lb: "1"}};
  const nativeButton = photo();
  const lightbox = {...node(), open: true,
    close() { this.open = false; this.send("close"); },
    querySelector: key => key === ".lb-img" ? image : key === ".lb-native" ? nativeButton : count, querySelectorAll: () => [nav],
  };
  const postView = {querySelector: () => main, querySelectorAll: () => []};
  const zoom = vm.runInNewContext(load("photo-zoom.js") + "\n" + gallery + "\nshowPhoto(0); photoZoom", {
    lightbox, postView, currentPost, window, $: (key, root) => root.querySelector(key),
  });
  const click = (target = image) => lightbox.send("click", {target, clientX: 200, clientY: 400});
  const wheel = (deltaY, ctrlKey = true) => lightbox.send("wheel", {clientX: 200, clientY: 400, deltaY, ctrlKey});
  function drag(from, to, pointerType = "mouse") {
    const e = {isPrimary: true, button: 0, pointerId: 1, pointerType, clientY: 300};
    image.send("pointerdown", {...e, clientX: from});
    image.send("pointermove", {...e, clientX: to});
    image.send("pointerup", {...e, clientX: to});
    click();
  }
  return {zoom, currentPost, image, lightbox, nav, count, click, wheel, drag, writes, window, nativeButton};
}

test("1:1 выводит исходные пиксели при дробном DPI и сбрасывается при переходе к следующему фото", () => {
  for (const dpi of [1,1.25,1.5,2]) {
    const {image,nativeButton,click,window,nav,writes,drag} = fixture();
    window.devicePixelRatio = dpi;
    image.naturalWidth=1201; image.naturalHeight=801;
    click(nativeButton);
    drag(200, 257);
    const rect=image.getBoundingClientRect();
    assert.equal(Math.round(rect.width*dpi),1201);
    assert.equal(Math.round(rect.height*dpi),801);
    for (const n of [rect.left,rect.top]) assert.ok(Math.abs(n*dpi-Math.round(n*dpi))<1e-6);
    assert.equal(nativeButton.getAttribute("aria-pressed"),"true");
    assert.deepEqual(writes,["a"]);
    click(nav);
    assert.equal(nativeButton.getAttribute("aria-pressed"),"false");
    assert.equal(image.style.width,"");
    assert.deepEqual(writes,["a","b","b"]); // Главный снимок и полноэкранный img
  }
});

test("Клик приближает выбранную деталь и возвращает снимок целиком без загрузки и смены кадра", () => {
  const {click, image, count, writes, lightbox} = fixture();
  click();
  assert.equal(image.style.transform, "translate(200px, -100px)");
  assert.equal(image.style.width,"1200px");
  assert.equal(image.getAttribute("aria-pressed"), "true");
  click();
  assert.equal(image.style.transform, "");
  assert.equal(image.getAttribute("aria-pressed"), "false");
  assert.deepEqual(writes, ["a"]);
  assert.equal(count.textContent, "1 / 3");
  assert.equal(lightbox.open, true);
});

test("Ctrl + колесо сохраняет точку под курсором и ограничивает масштаб, обычное колесо листает только в 1×", () => {
  const {wheel, image, currentPost, writes} = fixture();
  assert.equal(wheel(-100), true);
  assert.equal(image.style.transform, "translate(50px, -25px)");
  assert.equal(image.style.width,"750px");
  wheel(-100);
  assert.equal(image.style.transform, "translate(112.5px, -56.25px)");
  assert.equal(image.style.width,"937.5px");
  for (let i = 0; i < 10; i++) wheel(-100);
  assert.equal(image.style.width,"3000px");
  wheel(100, false);
  assert.equal(currentPost.index, 0);
  for (let i = 0; i < 20; i++) wheel(100);
  assert.equal(image.style.transform, "");
  assert.deepEqual(writes, ["a"]);
  wheel(100, false);
  assert.equal(currentPost.index, 1);
});

test("Перетаскивание и смахивание не создают случайный клик, смена кадра сбрасывает увеличение", () => {
  const {click, drag, image, nav, count, zoom, window} = fixture();
  click();
  drag(300, 1000);
  assert.equal(image.style.transform, "translate(300px, -100px)");
  image.clientWidth = 250;
  window.send("resize");
  assert.equal(image.style.transform, "translate(125px, -100px)");
  drag(400, 200, "touch");
  assert.equal(count.textContent, "1 / 3");
  click(nav);
  assert.equal(count.textContent, "2 / 3");
  assert.equal(image.style.transform, "");
  drag(400, 200, "touch");
  assert.equal(count.textContent, "3 / 3");
  assert.equal(zoom.reset(), false);
});

test("Одиночный снимок увеличивается мышью и клавиатурой, возврат и закрытие сбрасывают масштаб", () => {
  const {click, image, lightbox, nav, zoom, writes} = fixture(["a"]);
  assert.ok(nav.hidden);
  click();
  assert.equal(zoom.reset(), true);
  assert.equal(zoom.reset(), false);
  assert.equal(lightbox.open, true);
  assert.ok(image.send("keydown", {key: "Enter"}));
  assert.equal(image.style.transform, "translate(0px, 0px)");
  click(lightbox);
  assert.equal(lightbox.open, false);
  assert.equal(image.style.transform, "");
  assert.deepEqual(writes, ["a"]);
});
