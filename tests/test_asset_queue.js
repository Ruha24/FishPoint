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

test("Три сетевых фото могут идти с одного сайта, а кэш не ждёт их", () => {
  const {image, visible, requests} = fixture(new Set(["cached"]));
  const feed = ["a","b","c","d","e"].map(k => image(k, "farmtrof"));
  visible(...feed);
  assert.deepEqual(requests, ["a", "b", "c"]);
  const disk = image("cached", "farmtrof");
  visible(disk);
  assert.deepEqual(requests, ["a", "b", "c", "cached"]);
  disk.finish();
  assert.equal(requests.length, 4);
  feed[0].finish();
  feed[2].finish("error");
  assert.deepEqual(requests, ["a", "b", "c", "cached", "d", "e"]);
});

test("Разные источники стартуют вместе, запросы интерфейса сохраняют свободные места", () => {
  const {image, visible, requests} = fixture();
  const first = image("ft", "farmtrof"), next = image("ft2", "farmtrof");
  const rf = image("rf", "rf4map"), second = image("rf2", "rf4map");
  visible(first, next, image("ft3", "farmtrof"), rf, second, image("icon"));
  assert.deepEqual(requests, ["ft", "rf", "ft2"]);
  rf.finish("error");
  assert.equal(requests.at(-1), "rf2");
  first.finish();
  second.finish();
  assert.deepEqual(requests, ["ft", "rf", "ft2", "rf2", "ft3", "icon"]);
});

test("Карточки за экраном и удалённые элементы не запускают загрузку", () => {
  const {image, visible, requests, hide, edge, remove} = fixture();
  const first = image("a", "farmtrof"), hidden = image("b", "farmtrof");
  const removed = image("c", "farmtrof"), last = image("d", "farmtrof");
  edge(hidden);
  assert.deepEqual(requests, []);
  visible(first, image("x","farmtrof"), image("y","farmtrof"), hidden, removed, last);
  hide(hidden);
  remove(removed);
  remove(first);
  assert.deepEqual(requests, ["a", "x", "y", "d"]);
  first.finish();
  visible(hidden);
  assert.equal(requests.length, 4);
  last.finish();
  assert.deepEqual(requests, ["a", "x", "y", "d", "b"]);
});

test("Галерея получает свободные места раньше ленты, закрытая галерея освобождает очередь", () => {
  const {document, image, visible, requests, remove} = fixture();
  const first = image("cover", "farmtrof"), middle = image("x","farmtrof"), end = image("y","rf4map");
  visible(first, middle, end, image("feed", "farmtrof"));
  document.modal = true;
  const thumb = image("thumb", "farmtrof", true), extra = image("extra", "farmtrof", true);
  const skipped = image("skipped", "farmtrof", true);
  first.finish();
  middle.finish();
  assert.deepEqual(requests, ["cover", "y", "x", "thumb", "extra"]);
  document.modal = false;
  document.dispatchEvent(new Event("close"));
  remove(thumb);
  remove(extra);
  remove(skipped);
  assert.deepEqual(requests, ["cover", "y", "x", "thumb", "extra", "feed"]);
});

test("Открытый снимок снасти идёт первым и не блокирует соседние миниатюры", () => {
  const {document, image, requests} = fixture(new Set(["cached"]));
  document.modal = true;
  document.hidden = true;
  document.main = { complete: false, getAttribute: () => "rig" };
  image("first", "farmtrof", true);
  image("cached", "farmtrof", true);
  image("second", "farmtrof", true);
  image("third", "farmtrof", true);
  const rig = image("rig", "farmtrof", true);
  document.hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  assert.deepEqual(requests, ["rig", "cached", "first", "second"]);
  document.main.complete = true;
  rig.finish("error");
  assert.deepEqual(requests, ["rig", "cached", "first", "second", "third"]);
});

test("Скрытое окно ждёт, таймаут и запоздалая загрузка не повторяют запрос", () => {
  const {document, image, visible, requests, timers} = fixture();
  document.hidden = true;
  const first = image("ft", "farmtrof"), second = image("next", "farmtrof");
  visible(first, second, image("a", "farmtrof"), image("b", "farmtrof"), image("last", "farmtrof"));
  assert.deepEqual(requests, []);
  document.hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  assert.deepEqual(requests, ["ft","next","a"]);
  [...timers][0]();
  first.finish();
  assert.deepEqual(requests, ["ft","next","a","b"]);
  second.finish();
  assert.deepEqual(requests, ["ft","next","a","b","last"]);
});
