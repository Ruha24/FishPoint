// node --test tests/test_builds.js
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const load = name => fs.readFileSync(path.join(__dirname, "../web", name), "utf8");
const app = load("app.js");
const definitions = app.slice(app.indexOf("const SRC ="), app.indexOf("const TOD =")) +
  app.slice(app.indexOf("const esc ="), app.indexOf("const moscowClock ="));
const builds = app.slice(app.indexOf("/* ---------- сборки:"), app.indexOf("function fishIndex("));
const post = app.slice(app.indexOf("function postInfo("), app.indexOf("function postGallery(")) +
  app.slice(app.indexOf("const ingredientCatalog ="), app.indexOf("let noteTimer =")) +
  app.slice(app.indexOf("function img("), app.indexOf("function highlight(")) +
  app.slice(app.indexOf("function showRigPhoto("), app.indexOf("function refreshPostRig("));
const shop = JSON.parse(load("shop.json"));
const rigs = JSON.parse(load("rigs.json"));
const guideCatalog = JSON.parse(load("guides.json"));

async function fixture() {
  const S = { fish: [], days: 0, q: "", wbs: ["komarinoe"] };
  const canon = val => val.toLowerCase().replace(/ё/g, "е");
  const ctx = vm.createContext({
    S, DB: { fishName: name => name, wbMap: { komarinoe: { level: 1 } } },
    document: { getElementById: () => ({}) }, fetch: async () => ({json: async () => shop}),
    $: () => ({ addEventListener() {} }), tokens: () => S.q ? [canon(S.q)] : [],
    speciesRank: () => [], plural: (_n, str) => str, when: () => "",
    postSource: () => "RF4Map", visibleFlag: () => true, flagTag: () => "",
    photoRigs: { url: () => null },
    showPhoto: i => { ctx.shown = i; },
    guideCatalog, lastRes: [],
  });
  const f = vm.runInContext([load("gear.js"), definitions, builds, post,
    "({gear, waterGuides, matchesBuildPost, buildFilterHtml, BF, buildKey, buildCard, buildPasses, sortedBuilds, " +
    "setPostRig, chooseRig, rigPhotoIndex, postInfo, showRigPhoto, img})"].join("\n"), ctx);
  await f.gear.load();
  return { ...f, S, ctx };
}

test("В NEREST остаются только пары удилище и катушка независимо от периода", async () => {
  const { waterGuides, S, buildFilterHtml } = await fixture();
  S.days = 3;
  for (const [slug, entries] of Object.entries(guideCatalog.waters)) {
    const expected = entries.map(([id]) => id).filter(id => guideCatalog.kits[id].rod && guideCatalog.kits[id].reel);
    assert.deepEqual(Array.from(waterGuides(slug), g => g.id).sort(), expected.sort(), slug);
  }
  assert.match(buildFilterHtml(), /Comfort FD390/);
  assert.doesNotMatch(buildFilterHtml(), /TeleStick TL13|Belmor Pole 7/);
  S.q = "TeleStick TL13";
  assert.equal(waterGuides("komarinoe").length, 0);
  S.q = "";
  S.buildSource = "posts";
  assert.equal(waterGuides("komarinoe").length, 0);
});

test("Фильтры бюджета, рыбы, уровня и модели одновременно действуют на рекомендации", async () => {
  const { waterGuides, S, BF } = await fixture();
  S.level = "1";
  const tips = () => waterGuides("komarinoe");
  assert.equal(tips().length, 0);
  S.level = "12";
  S.budget = "398";
  assert.equal(tips().length, 1);
  assert.equal(tips()[0].id, "031");
  S.budget = "397.99";
  assert.equal(tips().length, 0);
  S.budget = "398";
  S.fish = ["Карась серебряный"];
  assert.equal(tips().length, 1);
  S.fish = ["Лещ"];
  assert.equal(tips().length, 0);
  S.fish = [];
  BF.model = "Нет такой модели";
  assert.equal(tips().length, 0);
});

test("Бюджет учитывает цены указанных снастей, уровень зависит от пары", async () => {
  const { matchesBuildPost, gear, S } = await fixture();
  const posts = Object.values(rigs).map(rod => ({ rod, values: {} }));
  const p = posts.find(x => x.rod.reel && x.rod.line && gear.requirements(x).price && gear.requirements(x).level > 1);
  const { price, level } = gear.requirements(p);
  assert.equal(matchesBuildPost(p), true);
  S.buildSource = "guide";
  assert.equal(matchesBuildPost(p), false);
  S.buildSource = "posts";
  S.budget = String(price);
  S.level = String(level);
  assert.equal(matchesBuildPost(p), true);
  assert.equal(matchesBuildPost({ rod: { ...p.rod, line: "" }, values: {} }), true);
  assert.equal(matchesBuildPost({ rod: { ...p.rod, hook: "?" }, values: {} }), false);
  S.budget = String(price - 0.01);
  assert.equal(matchesBuildPost(p), false);
  S.budget = "";
  S.level = String(level - 1);
  assert.equal(matchesBuildPost(p), false);
});

test("Уровни относятся к тем же моделям и сериям, что и цены", async () => {
  const { gear } = await fixture();
  for (const [kind, slug, , rows] of shop.series) {
    if (kind === "rod" || kind === "reel") assert.equal(rows.length, shop.levels[slug].length);
  }
  assert.equal(gear.match("rod", "Westhill Wingate FF110H").level, 20);
  assert.equal(gear.match("reel", "Express Fishing Spark 2 2000S").level, null);
});

const rod = { name: "Westhill Wingate FF130XH", reel: "Beluga Tagara II 6000", line: "Snake Invisible 7LB EMD 100m" };
const playerPost = (kit, values = {}) => ({ id: "p", source: "rf4map", species: [], flags: [], values, rod: kit, media: ["/a.jpg", "/b.jpg"] });
function card(p) {
  const s = { id: "lake:1-1", waterbodyName: "Озеро", coord: "1:1" };
  return { key: "key", latest: { p, s }, items: [{ p, s }], spots: new Map([[s.id, 1]]) };
}

test("Фотография и текст дополняют карточку, пост и фильтры без дублей", async () => {
  const { buildCard, buildPasses, BF, postInfo, setPostRig, gear } = await fixture();
  const kit = { ...rod, photo: 0, leader: "Плетёный шнур 6,8 кг", rig: "Петля", test: "40–160 г",
    quivertip: "Heavy", float: "Alfa", sinker: "Груша", feeder: "Flex", bell: "Fox",
    shockleader: "Нейлон 49 кг", lure: "Поппер", dip: "Банан", extras: ["Бусина <1>", "Бусина <1>"] };
  const p = playerPost(undefined, { rig: { text: "На скрине" }, hook: { text: "S4" }, bait: { text: "Поппер" } });
  p.source = "farmtrof";
  assert.equal(setPostRig(p, kit), true);
  const html = buildCard(card(p));
  assert.match(html, /data-rig-photo="0"/);
  assert.match(html, /с фото/);
  assert.match(html, /из поста/);
  assert.match(p._t, /бусина/);
  assert.equal(gear.parts(p).length, 6);
  for (const view of [html, postInfo(p)]) {
    for (const value of [...Object.values(rod), "Поппер", "Петля", "S4", "Банан", "Heavy", "Fox",
      "Нейлон 49 кг", "Груша", "Flex", "Alfa", "40–160 г", "Бусина &lt;1&gt;"]) {
      assert.equal(view.split(value).length, 2, value);
    }
    assert.doesNotMatch(view, /На скрине|<1>/);
  }
  Object.assign(BF, { rig: "Петля", model: rod.name, lead: "5-10" });
  assert.equal(buildPasses(p), true);
  BF.lead = "20-40";
  assert.equal(buildPasses(p), false);
});

test("Пара без лески полная и приоритетнее снимка с леской без катушки", async () => {
  const { buildCard, matchesBuildPost, chooseRig, gear, S } = await fixture();
  const pair = { name: rod.name, reel: rod.reel };
  const partial = { name: rod.name, line: rod.line, hook: "S4", bait: "Мотыль" };
  const p = playerPost(pair);
  assert.equal(chooseRig(p, partial, pair), pair);
  assert.equal(chooseRig(p, pair, partial), pair);
  const price = gear.requirements(p).price;
  assert.ok(price > 0);
  assert.equal(gear.requirements(playerPost(rod)).price, Math.round((price + gear.match("line", rod.line).price) * 100) / 100);
  S.budget = String(price);
  for (const line of [undefined, "", "На скрине", "—", "?"]) {
    const item = playerPost({...pair, line});
    assert.equal(matchesBuildPost(item), true);
    assert.doesNotMatch(buildCard(card(item)), /Неполная сборка|Леска/);
  }
  assert.equal(matchesBuildPost(playerPost(rod)), false);
  assert.match(buildCard(card(playerPost(rod))), /Леска/);
  S.budget = String(price - 0.01);
  assert.equal(matchesBuildPost(p), false);
});

test("Без удилища или катушки нет карточек и фильтров сборок, сами посты доступны", async () => {
  const { matchesBuildPost, buildKey, buildCard, buildFilterHtml, sortedBuilds, postInfo, ctx, S } = await fixture();
  const partial = [
    playerPost({ reel: rod.reel, line: rod.line }), playerPost({ name: rod.name, hook: "S4" }),
    playerPost({ name: "Onega rods Soul Pole 7", type: "Маховое", line: rod.line, float: "Syberia Styro B2 2G" }),
    playerPost({ type: "Маховое", line: rod.line, hook: "S4" }),
    ...["—", "На скрине", "без катушки", "Не указана", ""].map(reel => playerPost({ ...rod, reel })),
    ...["—", "На фото", "Нет", "Не указано", ""].map(name => playerPost({ ...rod, name })),
  ];
  S.buildSource = "posts";
  ctx.lastRes = [{ s: {id:"lake:1"}, posts: partial }];
  assert.equal(sortedBuilds().length, 0);
  assert.doesNotMatch(buildFilterHtml(), /Wingate|Soul Pole/);
  for (const p of partial) {
    assert.equal(buildKey(p), null);
    assert.equal(matchesBuildPost(p), false);
    assert.equal(buildCard(card(p)), "");
  }
  assert.match(postInfo(partial[0]), /Beluga Tagara II 6000/);
  assert.match(postInfo(partial[2]), /Onega rods Soul Pole 7/);
  S.budget = "1000000";
  for (const p of partial) assert.equal(matchesBuildPost(p), false);
});

test("Деталь из текста дополняет снимок, две разные фотографии не объединяются", async () => {
  const { matchesBuildPost, chooseRig, setPostRig, buildCard } = await fixture();
  const rodOnly = { name: rod.name }, reelOnly = { reel: rod.reel, line: rod.line, hook: "S4" };
  const p = playerPost(rodOnly);
  setPostRig(p, reelOnly);
  assert.equal(matchesBuildPost(p), false);
  const mixed = playerPost(reelOnly, { reel: {text: rod.reel} });
  assert.equal(matchesBuildPost(mixed), false);
  assert.equal(setPostRig(mixed, rodOnly), true);
  assert.equal(matchesBuildPost(mixed), true);
  assert.match(buildCard(card(mixed)), /из поста/);
  assert.equal(matchesBuildPost(playerPost(undefined, {rod: {text: rod.name}, reel: {text: rod.reel}})), true);
  const pole = { name:"Onega rods Soul Pole 7", type:"Маховое", hook:"S4", bait:"Мотыль", line:rod.line };
  assert.equal(chooseRig(p, pole, rod), rod);
});

test("Артикул приманки сопоставляется без бренда, остальные наживки сохраняются", async () => {
  const { buildCard, postInfo, BF, buildPasses } = await fixture();
  const p = playerPost({ ...rod, lure: "Ylin-Uistin Orig Popper 4-F006", leader: "Плетёный шнур 6,8 кг" }, {
    bait: { text: "Orig Popper 4-F006 + Мотыль" },
    lureset: { text: "Orig Popper 4-F008" },
    leader: { text: "Плетёный шнур, 6.8 кг, 60 см" },
  });
  for (const html of [buildCard(card(p)), postInfo(p)]) {
    assert.equal(html.split("Orig Popper 4-F006").length, 2);
    assert.match(html, /Ylin-Uistin Orig Popper 4-F006/);
    assert.match(html, /Orig Popper 4-F008/);
    assert.match(html, /Мотыль/);
    assert.match(html, /60 см/);
  }
  BF.lead = "5-10";
  assert.equal(buildPasses(p), true);
});

test("Более полный снимок заменяет старый вместе с ключом, ценой и поиском", async () => {
  const { buildKey, gear, setPostRig } = await fixture();
  const p = playerPost({ name: rod.name, reel: rod.reel, leader: "Старый поводок" });
  const old = buildKey(p);
  assert.equal(gear.requirements(p).price, null);
  assert.equal(setPostRig(p, { ...rod, feeder: "Новая" }), true);
  assert.notEqual(buildKey(p), old);
  assert.ok(gear.requirements(p).price > 0);
  assert.match(p._t, /новая/);
  assert.doesNotMatch(p._t, /старый/);
  assert.equal(p.rod.leader, undefined);
  assert.equal(setPostRig(p, { name: rod.name, hook: "S4" }), false);
  for (const extra of [{ feeder: "Другая" }, { bait: "Мотыль" }, { shockleader: "Нейлон" }, { extras: ["Бусина"] }]) {
    assert.notEqual(buildKey(p), buildKey(playerPost({ ...p.rod, ...extra })));
  }
});

test("Фото снасти находится по хешу после перестановки и удаления дубликатов", async () => {
  const { showRigPhoto, chooseRig, ctx, img } = await fixture();
  const photoHash = "a".repeat(64), kit = { ...rod, photoHash, photo: 0 };
  const p = playerPost();
  assert.equal(chooseRig(p, kit), undefined);
  p.media = ["/1.jpg", "/1.jpg", "", "/media/" + photoHash + ".jpg"];
  p.rod = chooseRig(p, kit);
  assert.equal(p.rod.photo, 3);
  assert.equal(kit.photo, 0);
  ctx.currentPost = { p, photos: [...new Set(p.media.filter(Boolean).map(img))] };
  showRigPhoto();
  assert.equal(ctx.shown, 1);
});

test("Результат из галереи сразу обновляет пост, сборки и поиск, повторная загрузка работает по хешу", async () => {
  const { ctx, S, buildKey, gear } = await fixture();
  const id = "b".repeat(64), path = "/media/telegram/bb/" + id + ".jpg";
  const p = playerPost();
  p.media = ["/other", path];
  ctx.DB.spots = [{posts: [p]}];
  S.tab = "builds";
  const cachedId = "a".repeat(64), data = { rigs: {}, pending: [], cached: [cachedId] };
  let paints = 0, refreshed, onLoad, callback;
  ctx.document.addEventListener = (name, fn) => { if (name === "load") onLoad = fn; };
  ctx.render = () => paints++;
  ctx.refreshPostRig = post => { refreshed = post; };
  ctx.setTimeout = fn => { callback = fn; return 123; };
  ctx.clearTimeout = () => {};
  const requests = [];
  ctx.fetch = async (path, options) => {
    requests.push(options.headers["X-FishPoint-Photo-Cache"]);
    return {ok: path === "/api/rigs", json: async () => data};
  };
  const reader = vm.runInContext(load("photo-rigs.js") + "\nphotoRigs", ctx);
  assert.equal(buildKey(p), null);
  assert.equal(gear.requirements(p).price, null);
  await reader.sync();
  assert.equal(reader.url(path), "/photos/" + id);
  assert.equal(reader.cached(reader.url(path)), false);
  assert.equal(reader.cached("/photos/" + cachedId), true);
  assert.equal(reader.url("https://example.org/" + id + ".jpg"), null);
  onLoad({target: { tagName: "IMG", getAttribute: () => reader.url(path) }});
  assert.equal(reader.cached(reader.url(path)), true);
  data.rigs[id] = {...rod, lure: "Zeiman Lurker 100-03"};
  await callback();
  assert.equal(refreshed, p);
  assert.equal(paints, 1);
  assert.ok(buildKey(p));
  assert.ok(gear.requirements(p).price > 0);
  assert.match(p._t, /zeiman lurker 100-03/);
  assert.equal(p.rod.photo, 1);
  assert.equal(reader.best({...p, media: [path]}).photo, 0);
  assert.equal(reader.best({...p, media: []}), undefined);
  await reader.sync();
  assert.equal(paints, 1);
  assert.deepEqual(requests, ["1", undefined, undefined]);
});
