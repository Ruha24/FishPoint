// node --test tests/test_builds.js
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const load = name => fs.readFileSync(path.join(__dirname, "../web", name), "utf8");
const app = load("app.js");
const builds = app.slice(app.indexOf("/* ---------- сборки:"), app.indexOf("function fishIndex("));
const shop = JSON.parse(load("shop.json"));
const rigs = JSON.parse(load("rigs.json"));
const guideCatalog = JSON.parse(load("guides.json"));

async function fixture() {
  const S = { fish: [], days: 0, q: "", wbs: ["komarinoe"] };
  const canon = val => val.toLowerCase().replace(/ё/g, "е");
  const ctx = vm.createContext({
    S, DB: { fishName: name => name, wbMap: { komarinoe: { level: 1 } } },
    document: { getElementById: () => ({}) }, fetch: async () => ({json: async () => shop}),
    $: () => ({ addEventListener() {} }), esc: String, norm: canon, tokens: () => S.q ? [canon(S.q)] : [],
    guideCatalog, lastRes: [],
  });
  const f = vm.runInContext(load("gear.js") + "\n" + builds + "\n({gear, waterGuides, matchesBuildPost, buildFilterHtml, BF})", ctx);
  await f.gear.load();
  return { ...f, S };
}

test("Период ограничивает посты, NEREST доступен даже при пустом списке игроков", async () => {
  const { waterGuides, S, buildFilterHtml } = await fixture();
  S.days = 3;
  for (const slug of Object.keys(guideCatalog.waters)) assert.equal(waterGuides(slug).length, 4);
  assert.match(buildFilterHtml(), /TeleStick TL13/);
  S.buildSource = "posts";
  assert.equal(waterGuides("komarinoe").length, 0);
});

test("Фильтры бюджета, рыбы, уровня и модели одновременно действуют на рекомендации", async () => {
  const { waterGuides, S, BF } = await fixture();
  S.level = "1";
  const tips = () => waterGuides("komarinoe");
  assert.equal(tips().length, 1);
  assert.equal(tips()[0].id, "001");
  S.budget = "26.99";
  assert.equal(tips().length, 0);
  S.budget = "27";
  S.fish = ["Ротан"];
  assert.equal(tips().length, 1);
  S.fish = ["Лещ"];
  assert.equal(tips().length, 0);
  S.fish = [];
  BF.model = "Нет такой модели";
  assert.equal(tips().length, 0);
});

test("Сборка игрока доступна по цене всех указанных снастей с леской и уровню пары", async () => {
  const { matchesBuildPost, gear, S } = await fixture();
  const posts = Object.values(rigs).map(rod => ({ rod, values: {} }));
  const p = posts.find(x => x.rod.reel && gear.requirements(x).price && gear.requirements(x).level > 1);
  const { price, level } = gear.requirements(p);
  assert.equal(matchesBuildPost(p), true);
  S.buildSource = "guide";
  assert.equal(matchesBuildPost(p), false);
  S.buildSource = "posts";
  S.budget = String(price);
  S.level = String(level);
  assert.equal(matchesBuildPost(p), true);
  assert.equal(matchesBuildPost({ rod: { ...p.rod, line: "" }, values: {} }), false);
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
