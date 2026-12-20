const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const read = file => fs.readFileSync(path.join(__dirname, "../web", file), "utf8");
const app = read("app.js");

function setup() {
  const document = new EventTarget(), window = new EventTarget();
  const photo = {open: false}, post = {open: false}, gear = {open: false};
  const drawer = {hidden: true}, main = {scrollTop: 0}, grid = {scrollTop: 0};
  for (const modal of [photo, post, gear]) {
    modal.close = () => { modal.open = false; };
    modal.dispatchEvent = () => true;
  }
  const nodes = {"#grid": grid, main, "#gearCalc": gear, "#drawer": drawer, "#q": {}};
  const history = {
    length: 1,
    replaceState(state) { this.marker = state; },
    pushState(state, title, url) { this.url = url; this.length++; },
  };
  const ctx = {
    document, window, Event, URLSearchParams, history, location: {pathname: "/"},
    lightbox: photo, postView: post, photoZoom: { reset() {
      const zoomed = photo.zoomed;
      photo.zoomed = false;
      return zoomed;
    }},
    $: key => nodes[key], closeDrawer() { drawer.hidden = true; },
    S: {tab: "spots", view: "fish", wbs: [], days: 3, q: "щука"},
    shown: 48, openFish: null, openBuild: null, drawerFor: null,
    fishSpot: null, DB: {wbMap: {lake: {}}}, qTimer: null,
    findFishSpot: id => id && {id}, selectFishSpot: () => { ctx.fishSpot = null; },
    save() {}, clearTimeout() {}, render() {}, performance: {now: () => ctx.now}, now: 1000,
  };
  document.querySelector = () => ctx.modal;
  vm.runInNewContext(read("navigation.js") + "\n" +
    app.slice(app.indexOf("const pageTrail ="), app.indexOf("connectBackButton(navigateBack);")) +
    "connectBackButton(navigateBack);", ctx);
  const send = (target, type, data) => !target.dispatchEvent(Object.assign(new Event(type, {cancelable: true}), data));
  const mouse = (button = 3) => ["mousedown", "mouseup", "auxclick"].map(type => send(document, type, {button}));
  const key = (key, extra) => send(document, "keydown", {key, ...extra});
  const pop = () => send(window, "popstate", {state: history.marker});
  send(document, "pointerdown", {});
  return {ctx, photo, post, gear, drawer, main, key, mouse, pop};
}

test("«Назад» убирает один слой за нажатие, обычные кнопки и «Вперёд» работают как прежде", () => {
  const {ctx, photo, post, gear, drawer, mouse, key} = setup();
  photo.open = photo.zoomed = post.open = true;
  drawer.hidden = false;
  for (const button of [0, 1, 2, 4]) assert.deepEqual(mouse(button), [false, false, false]);
  assert.equal(key("ArrowLeft"), false);
  assert.equal(photo.zoomed, true);
  assert.deepEqual(mouse(), [true, true, true]);
  assert.ok(!photo.zoomed && photo.open && post.open);
  assert.ok(key("ArrowLeft", {altKey: true}));
  assert.ok(!photo.open && post.open);
  gear.open = true;
  assert.ok(key("BrowserBack"));
  assert.ok(!gear.open && post.open);
  mouse();
  assert.ok(!post.open && !drawer.hidden);
  mouse();
  assert.ok(drawer.hidden);
  ctx.modal = {dispatchEvent(e) { assert.equal(e.type, "cancel"); return false; },
    close() { assert.fail("Нельзя закрыть редактор после отмены"); }};
  mouse();
});

test("Переход назад восстанавливает ленту, прокрутку и вид без отката фильтра", () => {
  const {ctx, main, mouse} = setup();
  const {S, rememberPage} = ctx;
  rememberPage();
  S.wbs = ["lake"];
  main.scrollTop = 320;
  ctx.shown = 96;
  rememberPage();
  ctx.openFish = "Щука";
  ctx.fishSpot = {id: "lake:1-1"};
  rememberPage();
  S.tab = "journal"; S.q = ""; S.days = 7; S.wbs = [];
  ctx.openFish = ctx.fishSpot = null; ctx.shown = 48; main.scrollTop = 0;
  mouse();
  assert.equal(ctx.openFish, "Щука");
  assert.equal(ctx.fishSpot?.id, "lake:1-1");
  assert.equal(S.q, "щука");
  assert.equal(S.days, 7);
  mouse();
  assert.ok(!ctx.fishSpot && ctx.openFish);
  mouse();
  assert.equal(ctx.openFish, null);
  assert.equal(ctx.shown, 96);
  assert.equal(main.scrollTop, 320);
  assert.equal(S.wbs[0], "lake");
  mouse();
  assert.equal(S.wbs.length, 0);
});

test("Системная команда браузера учитывается один раз вместе с кнопкой мыши", () => {
  const {ctx, post, photo, mouse, pop} = setup();
  ctx.currentPost = {s: {id: "lake:1-1"}, p: {id: 42}};
  photo.open = photo.zoomed = post.open = true;
  mouse();
  pop();
  assert.ok(!photo.zoomed && photo.open && post.open);
  assert.equal(ctx.history.url, "#spot=lake%3A1-1&post=42");
  ctx.now += 400;
  pop();
  assert.ok(!photo.open && post.open);
});
