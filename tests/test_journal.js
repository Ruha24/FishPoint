// node --test tests/test_journal.js
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const source = fs.readFileSync(path.join(__dirname, "../web/journal.js"), "utf8");

function fixture() {
  const grid = { addEventListener() {} };
  const S = { wbs: [], q: "" };
  const DB = { waterbodies: [{ slug: "amber", name: "Янтарное" }, { slug: "kuori", name: "Куори" }] };
  const context = {
    S, DB, document: { getElementById: () => grid }, $: key => key === "#grid" ? grid : {},
    esc: s => String(s ?? "").replaceAll("<", "&lt;"), norm: s => s.toLowerCase(), plural: (n, term) => term,
    parseCoord: s => /^\d+:\d+$/.test(s) ? s : null,
  };
  const journal = vm.runInNewContext(source + "\njournal", context);
  const render = (water, q = "") => {
    S.wbs = water ? [water] : [];
    S.q = q;
    journal.render();
    return grid.innerHTML;
  };
  return { journal, render };
}

const row = {
  water: "amber", id: "session-1", ts: 100, date: "2026-12-19", minutes: 90, silver: 180.75,
  bite: "Отличный", note: "Вечер",
  catches: [
    { fish: "Плотва", count: 8, bait: "Опарыш" },
    { fish: "Щука", count: 1, bait: "Живец", trophy: true, weight: 14.005, coord: "47:111" },
    { fish: "Щука", count: 1, bait: "Живец", trophy: true, weight: 12.52, coord: "48:109" },
  ],
};

test("Результат рыбалки относится к водоёму, у каждого трофея своя точка", () => {
  const { journal, render } = fixture();
  const input = structuredClone(row);
  input.coord = "11:22";
  input.catches[0].coord = "33:44";
  journal.restore([input]);
  assert.deepEqual(JSON.parse(JSON.stringify(journal.snapshot())), [row]);
  const card = render("amber");
  assert.match(card, /Улов · 10 шт\./);
  assert.match(card, /Трофеи<\/dt><dd>2/);
  assert.match(card, /120,5 в час/);
  assert.equal(card.match(/data-copy=/g).length, 2);
  assert.match(card, /14,005 кг/);
  assert.doesNotMatch(render("kuori"), /Плотва/);
});

test("Среднее учитывает длительность рыбалок, ноль и незаполненный доход", () => {
  const { journal, render } = fixture();
  journal.restore([row, { ...row, id: "2", minutes: 60, silver: 0, catches: [] },
    { ...row, id: "3", minutes: 120, silver: null, catches: [] }]);
  const card = render("amber");
  assert.match(card, /Серебро в час<\/dt><dd>72,3/);
  assert.match(card, /4 ч 30 мин/);
  assert.match(card, /Без улова/);
});

test("Импорт учитывает правки без дублирования и пропускает повреждённые записи", () => {
  const { journal, render } = fixture();
  journal.restore(undefined);
  assert.equal(journal.merge([null, {}, { ...row, date: "2026-02-31" }, { ...row, minutes: -1 }]), 0);
  assert.equal(journal.merge([row, row]), 1);
  assert.equal(journal.merge([{ ...row, ts: 200, note: "<script>" }]), 0);
  journal.merge([row]);
  assert.equal(journal.snapshot().length, 1);
  assert.equal(journal.snapshot()[0].note, "<script>");
  assert.doesNotMatch(render("amber"), /<script>/);
  assert.match(render("amber"), /&lt;script>/);
});

test("Поиск по водоёму, названию рыбы, наживке, дате, трофею и его координатам", () => {
  const { journal, render } = fixture();
  journal.restore([row]);
  for (const q of ["янтарное щука", "ЖИВЕЦ", "19.12.2026", "трофей 47:111", "Вечер"]) {
    assert.match(render(null, q), /data-water="amber"/);
    assert.doesNotMatch(render(null, q), /data-water="kuori"/);
  }
  assert.doesNotMatch(render("amber", "Карп"), /j-entry/);
});
