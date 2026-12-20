// node --test tests/test_asset_queue.js
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const source = fs.readFileSync(path.join(__dirname, "../web/asset-cache.js"), "utf8");

function fixture(cached) {
  const document = new EventTarget(), requests = [], timers = new Set();
  let intersections, mutations;
  document.body = {};
  document.querySelector = selector => selector === "dialog[open]" ? document.modal : document.main;
  const ctx = {
    document, Node: { ELEMENT_NODE: 1 },
    setTimeout(fn) { timers.add(fn); return fn; },
    clearTimeout: fn => timers.delete(fn),
    IntersectionObserver: class {
      constructor(fn, options) {
        intersections = fn;
        assert.ok(!options.rootMargin || options.rootMargin === "0px");
      }
      observe() {}
      unobserve() {}
    },
    MutationObserver: class {
      constructor(fn) { mutations = fn; }
      observe() {}
    },
  };
  if (cached) ctx.photoRigs = { cached: url => cached.has(url) };
  vm.runInNewContext(source, ctx);
  function image(asset, photoSource, gallery = false) {
    const node = Object.assign(new EventTarget(), {
      dataset: { asset, photoSource }, nodeType: 1, isConnected: true,
      matches: () => true, closest: () => gallery && document.modal,
      hasAttribute: key => key === "data-gallery-photo" ? gallery : Boolean(node.src),
      finish: (type = "load") => node.dispatchEvent(new Event(type)),
    });
    Object.defineProperty(node, "src", {
      set: url => { requests.push(url); node.url = url; }, get: () => node.url,
    });
    mutations([{ addedNodes: [node], removedNodes: [] }]);
    return node;
  }
  const visible = (...nodes) => intersections(nodes.map(target =>
    ({target, isIntersecting: true, intersectionRatio: 1})));
  return { document, requests, image, visible, timers,
    hide: node => intersections([{target: node, isIntersecting: false, intersectionRatio: 0}]),
    edge: node => intersections([{target: node, isIntersecting: true, intersectionRatio: 0}]),
    remove(node) {
      node.isConnected = false;
      mutations([{ addedNodes: [], removedNodes: [node] }]);
    },
  };
}

test("У каждого сайта одно место для загрузки, общий предел с кэшем и значками — три", () => {
  const {image, visible, requests} = fixture(new Set(["cached"]));
  const first = image("ft", "farmtrof"), next = image("ft2", "farmtrof");
  const rf = image("rf", "rf4map"), second = image("rf2", "rf4map");
  const disk = image("cached", "farmtrof");
  visible(first, next, rf, second, disk, image("icon"));
  assert.deepEqual(requests, ["ft", "rf", "cached"]);
  disk.finish();
  assert.equal(requests.at(-1), "icon");
  rf.finish("error");
  assert.equal(requests.at(-1), "rf2");
  first.finish();
  assert.deepEqual(requests, ["ft", "rf", "cached", "icon", "rf2", "ft2"]);
});

test("Карточки за экраном и удалённые элементы не запускают загрузку", () => {
  const {image, visible, requests, hide, edge, remove} = fixture();
  const first = image("a", "farmtrof"), hidden = image("b", "farmtrof");
  const removed = image("c", "farmtrof"), last = image("d", "farmtrof");
  edge(hidden);
  assert.deepEqual(requests, []);
  visible(first, hidden, removed, last);
  hide(hidden);
  remove(removed);
  first.finish();
  last.finish();
  assert.deepEqual(requests, ["a", "d"]);
  visible(hidden);
  assert.deepEqual(requests, ["a", "d", "b"]);
});

test("Галерея получает следующий снимок раньше ленты, закрытая галерея освобождает очередь", () => {
  const {document, image, visible, requests, remove} = fixture();
  const first = image("cover", "farmtrof");
  visible(first, image("feed", "farmtrof"));
  document.modal = true;
  const thumb = image("thumb", "farmtrof", true), extra = image("extra", "farmtrof", true);
  first.finish();
  thumb.finish();
  extra.finish();
  assert.deepEqual(requests, ["cover", "thumb", "extra"]);
  document.modal = false;
  document.dispatchEvent(new Event("close"));
  assert.deepEqual(requests, ["cover", "thumb", "extra", "feed"]);

  document.modal = true;
  const active = image("last", "rf4map", true), skipped = image("skipped", "rf4map", true);
  document.modal = false;
  active.finish();
  // close доходит до document раньше, чем обработчик галереи удаляет миниатюры.
  document.dispatchEvent(new Event("close"));
  remove(skipped);
  assert.deepEqual(requests, ["cover", "thumb", "extra", "feed", "last"]);
});

test("Открытый снимок снасти идёт первым, миниатюры с диска ждать не должны", () => {
  const {document, image, requests} = fixture(new Set(["cached"]));
  document.modal = true;
  document.main = { complete: false, getAttribute: () => "rig" };
  image("first", "farmtrof", true);
  image("cached", "farmtrof", true);
  const rig = image("rig", "farmtrof", true);
  assert.deepEqual(requests, ["cached", "rig"]);
  document.main.complete = true;
  rig.finish();
  assert.deepEqual(requests, ["cached", "rig", "first"]);
});

test("После ошибки выбранного кадра оставшиеся снимки открываются", () => {
  const {document, image, requests} = fixture();
  document.modal = true;
  document.main = { complete: false, getAttribute: () => "unavailable" };
  image("first", "farmtrof", true);
  assert.deepEqual(requests, []);
  document.main.complete = true;
  document.matches = selector => selector.includes(".photo-main img");
  document.dispatchEvent(new Event("error"));
  assert.deepEqual(requests, ["first"]);
});

test("Скрытое окно ждёт, таймаут и запоздалая загрузка не повторяют запрос", () => {
  const {document, image, visible, requests, timers} = fixture();
  document.hidden = true;
  const first = image("ft", "farmtrof"), second = image("next", "farmtrof");
  visible(first, second, image("last", "farmtrof"));
  assert.deepEqual(requests, []);
  document.hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  assert.deepEqual(requests, ["ft"]);
  [...timers][0]();
  first.finish();
  assert.deepEqual(requests, ["ft", "next"]);
  second.finish();
  assert.deepEqual(requests, ["ft", "next", "last"]);
});
