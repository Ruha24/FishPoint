"use strict";

// Соединение живёт вместе со страницей, в том числе при повторном запуске через уже открытый Edge.
const windowSession = new EventSource("/api/window");

const SRC = "https://rf4-map.ru";
const PAGE = 48;
const DAY = 86400000;
const LABELS = {
  line: "Леска", leadcore: "Лидкор", shockleader: "Шок-лидер", rod: "Удилище", reel: "Катушка",
  square: "Квадрат", clip: "Клипса", depth: "Глубина", speed: "Скорость", retrieve: "Проводка", cast: "Заброс",
  gametime: "Время в игре", temperature: "Температура", method: "Вид ловли", bite: "Клёв", catchtime: "Время поимки", watertemp: "Темп. воды",
  rig: "Оснастка", bait: "Наживка", dip: "Дип", lureset: "Сборка приманок", leader: "Поводок", hook: "Крючок",
  type: "Тип", test: "Тест", float: "Поплавок", sinker: "Грузило", feeder: "Кормушка", bell: "Сигнализатор",
  lure: "Приманка", quivertip: "Квивертип", extras: "Ещё в сборке",
  gbase: "Основа", gadd: "Добавки", gflavor: "Ароматизатор", author: "Автор",
};
const POST_KEYS = ["clip", "method", "bite"];
const RIG_DETAILS = ["rig", "test", "quivertip", "float", "sinker", "feeder", "bell", "shockleader", "lure"];
const RIG_KEYS = ["rod", "reel", "line", "leadcore", "leader", "hook", "type", ...RIG_DETAILS];
const BAIT_KEYS = ["bait", "lureset", "dip"];
const GROUND_KEYS = ["gbase", "gadd", "gflavor"];
const POST_SECTIONS = new Set(["author", ...POST_KEYS, ...RIG_KEYS, ...BAIT_KEYS, ...GROUND_KEYS]);
const TOD = [
  ["morning", "Утро", "4–9"],
  ["day", "День", "10–16"],
  ["evening", "Вечер", "17–21"],
  ["night", "Ночь", "22–3"],
];
const TOD_NAME = Object.fromEntries(TOD.map(([k, n]) => [k, n.toLowerCase()]));
const hourPart = (h) => (h >= 4 && h <= 9 ? "morning" : h >= 10 && h <= 16 ? "day" : h >= 17 && h <= 21 ? "evening" : "night");
const STALE = 180 * 86400000;
const NO_COUNTRY = "none";
function cc(code) {
  if (!code || code === NO_COUNTRY) return '<span class="cc cc-none">?</span>';
  if (code === "other") return '<span class="cc">🌍</span>';
  return `<span class="cc cc-${esc(code)}">${esc(code.toUpperCase())}</span>`;
}
const HIDDEN_FLAGS = new Set(["фарм", "трофей", "квалификация", "уникальная", "разнорыбица", "задания"]);
const visibleFlag = f => !HIDDEN_FLAGS.has(f);
const flagTag = (f) => `<span class="tag t-${esc(f)}">${esc(f)}</span>`;
const $ = (s, r = document) => r.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const norm = (s) => String(s ?? "").toLowerCase().replace(/ё/g, "е");

const moscowClock = new Intl.DateTimeFormat("ru-RU", {
  timeZone: "Europe/Moscow", hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23",
});
const postDate = new Intl.DateTimeFormat("ru-RU", {
  timeZone: "Europe/Moscow", day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit",
});
let clockOffset = 0;
// Один реальный час соответствует игровым суткам.
const gameMinutes = ms => (ms % 3600000) / 2500;
function gameTime(ms) {
  const minutes = Math.floor(gameMinutes(ms));
  return [Math.floor(minutes / 60), minutes % 60].map(n => String(n).padStart(2, "0")).join(":");
}
function lakeLight(hour) {
  const fade = (start, end) => {
    const t = Math.max(0, Math.min(1, (hour - start) / (end - start)));
    return t * t * (3 - 2 * t);
  };
  // Днём непрозрачный верхний слой скрывает смену рассвета на закат.
  return {
    morning: fade(4, 6) * (1 - fade(11, 13)),
    evening: fade(13, 15) * (1 - fade(19.5, 22)),
    day: fade(6, 10) * (1 - fade(17, 19.5)),
    phase: hour < 4 || hour >= 22 ? "Ночь" : hour < 7 ? "Рассвет" :
      hour < 10 ? "Утро" : hour < 17 ? "День" : hour < 18.5 ? "Вечер" : "Закат",
  };
}
function updateLandscape(ms) {
  const light = lakeLight(gameMinutes(ms) / 60);
  if ($("#lightPhase").textContent !== light.phase) $("#lightPhase").textContent = light.phase;
  if (document.documentElement.dataset.scene !== "game") return;
  for (const key of ["morning", "evening", "day"]) {
    const layer = $("#" + key + "Light");
    const opacity = String(+light[key].toFixed(5));
    if (layer.style.opacity !== opacity) layer.style.opacity = opacity;
  }
}
function updateClocks() {
  const now = Date.now() + clockOffset;
  $("#mskClock").textContent = moscowClock.format(now);
  $("#gameClock").textContent = gameTime(now);
  updateLandscape(now);
}
async function syncClocks() {
  const start = Date.now();
  try {
    const r = await fetch("/api/clock", { cache: "no-store" });
    const { utcMs } = await r.json();
    if (!r.ok || !Number.isFinite(utcMs)) throw Error();
    // HTTP Date округлена до секунды. Не вносим погрешность, если часы ПК уже совпадают.
    const offset = utcMs + 500 - (start + Date.now()) / 2;
    clockOffset = Math.abs(offset) < 1000 ? 0 : offset;
    $("#clocks").title = "Синхронизировано с ФармТрофом";
  } catch {
    $("#clocks").title = "ФармТроф недоступен. Часы работают локально";
  }
  updateClocks();
}
updateClocks();
syncClocks();
setInterval(updateClocks, 500);
setInterval(syncClocks, 15 * 60 * 1000);

let DB = null;
// Личные данные хранятся в файле %LOCALAPPDATA%\FishPoint\user.json (через /api/user).
// localStorage только кэш: у exe порт меняется при каждом запуске, а вместе с ним и хранилище браузера.
let userTimer = null, userReady = false;
function lsSet(k, v) {
  try { localStorage.setItem(k, v); } catch {}
  if (userReady) { clearTimeout(userTimer); userTimer = setTimeout(() => pushUser(), 300); }
}
let favs = new Set(JSON.parse(localStorage.getItem("fp.favs") || "[]"));
let notes = JSON.parse(localStorage.getItem("fp.notes") || "{}");
const DEFAULTS = { q: "", budget: "", buildSource: "", cafeSort: "price", wbs: [], fish: [], flags: [], days: 0, level: "", sort: "name", view: "fish", countries: [], tab: "spots" };
const HIDDEN_POND = "strafnoi_prud";
function restoreFilters(filters) {
  const state = { ...DEFAULTS };
  for (const key of Object.keys(DEFAULTS)) {
    if (filters?.[key] !== undefined) state[key] = filters[key];
  }
  if (!["", "guide", "posts"].includes(state.buildSource)) state.buildSource = "";
  if (state.budget && !(Number(state.budget) > 0)) state.budget = "";
  if (!["price","unit","time","fresh"].includes(state.cafeSort)) state.cafeSort = "price";
  state.wbs = Array.isArray(state.wbs) ? state.wbs.filter(w => w !== HIDDEN_POND).slice(-1) : [];
  state.flags = []; // Фильтры легенды карты действуют только в текущем сеансе.
  return state;
}
let S = restoreFilters(JSON.parse(localStorage.getItem("fp.filters") || "{}"));
let shown = PAGE;
if (![0, 1, 3, 7, 14].includes(S.days)) S.days = 14;
if (S.view === "builds") { S.tab = "builds"; S.view = "fish"; }
if (!["spots", "builds", "cafe", "journal"].includes(S.tab)) S.tab = "spots";
let fishQuery = "";

async function load(applyLink = true) {
  try {
    const r = await fetch("/data/spots.json", { cache: "no-store" });
    if (!r.ok) throw new Error(r.status);
    DB = prepare(await r.json());
    S.fish = [...new Set(S.fish.map(DB.fishName))];
  } catch (e) {
    DB = null;
    $("#grid").innerHTML = "";
    showEmpty("Базы ещё нет", CFG.collector
      ? 'Нажмите «Обновить базу» вверху: приложение скачает точки с rf4-map.ru (займёт несколько минут).'
      : 'База скачивается автоматически. Если ничего не появилось, проверьте интернет и нажмите «Обновить базу» вверху.');
    $("#stamp").textContent = "нет данных";
    if (S.tab === "cafe" || S.tab === "journal") render();
    return;
  }
  const d = new Date(DB.generatedAt);
  recordDatabase(DB);
  $("#stamp").textContent = "база от " + d.toLocaleString("ru-RU", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  buildStatic();
  render();
  if (!applyLink) return;
  const h = new URLSearchParams(location.hash.slice(1));
  if (h.get("wb")) {
    S.wbs = h.get("wb").split(",").filter((w) => DB.wbMap[w]).slice(-1);
    if (h.get("view") === "builds") S.tab = "builds";
    else { S.tab = "spots"; S.view = ["fish", "spots", "map"].includes(h.get("view")) ? h.get("view") : "fish"; }
    openFish = h.get("fish") ? DB.fishName(h.get("fish")) : null;
    save();
    render();
  }
  if (["spots", "builds", "cafe", "journal"].includes(h.get("tab"))) { S.tab = h.get("tab"); save(); render(); }
  if (h.get("spot")) {
    if (h.has("post")) openPost(h.get("spot"), h.get("post"));
    else openSpot(h.get("spot"));
  }
}

let supplementalRigs = {};
let guideCatalog = { waters: {}, kits: {} };
async function loadGuides() {
  try {
    const data = await (await fetch("/guides.json")).json();
    if (data.waters && data.kits) guideCatalog = data;
  } catch { /* Сборки из постов работают и без справочника. */ }
}

async function loadRigs() {
  supplementalRigs = await fetch("/rigs.json").then(r => r.json()).catch(() => ({}));
}

function prepare(db) {
  db.waterbodies = db.waterbodies.filter(w => w.slug !== HIDDEN_POND)
    .sort((a, b) => (a.level ?? 0) - (b.level ?? 0) || a.name.localeCompare(b.name, "ru"));
  db.spots = db.spots.filter(s => s.waterbody !== HIDDEN_POND);
  const wbMap = Object.fromEntries(db.waterbodies.map((w) => [w.slug, w]));
  // Одна рыба под разными написаниями («Карп Кои Хи Уцури» / «Карп кои хи уцури», «Орендзи» / «орэндзи»):
  // сводим к самому частому варианту, при равенстве — к варианту с меньшим числом заглавных.
  const variants = new Map();
  for (const s of db.spots) for (const p of s.posts) for (const f of p.species) {
    const k = fishKey(f);
    if (!k) continue;
    const m = variants.get(k) || new Map();
    const name = String(f).replace(/\s+/g, " ").trim();
    m.set(name, (m.get(name) || 0) + 1);
    variants.set(k, m);
  }
  const caps = (x) => (x.match(/\p{Lu}/gu) || []).length;
  const canon = new Map([...variants].map(([k, m]) =>
    [k, [...m].sort((a, b) => b[1] - a[1] || caps(a[0]) - caps(b[0]) || a[0].localeCompare(b[0]))[0][0]]));
  for (const name of fishAliases.values()) canon.set(fishKey(name), name);
  for (const s of db.spots) for (const p of s.posts)
    p.species = [...new Set(p.species.map((f) => canon.get(fishKey(f))).filter(Boolean))];
  for (const s of db.spots) {
    s.level = s.level ?? wbMap[s.waterbody]?.level ?? null;
    const coordAlt = s.coord ? [s.coord, s.coord.replace(":", "-"), s.coord.replace(":", " ")].join(" ") : "";
    s._t = norm([s.waterbodyName, s.label, coordAlt, s.square].join(" "));
    for (const p of s.posts) {
      p._ts = p.date ? Date.parse(p.date) : 0;
      // В части старых постов весь рецепт попал в одну строку основы.
      const recipe = p.values.gbase?.text.match(/^(.+?)Добавки:\s*(.+?)Ароматизатор:\s*(.+)$/);
      if (recipe && !p.values.gadd && !p.values.gflavor) {
        GROUND_KEYS.forEach((key, i) => { p.values[key] = { text: recipe[i + 1].trim(), number: null }; });
      }
      setPostRig(p, photoRigs.best(p, supplementalRigs[p.id]));
      p._parts = Array.isArray(p.hours) ? [...new Set(p.hours.map(hourPart))] : [];
    }
    s.posts.sort((a, b) => b._ts - a._ts);
  }
  db.wbMap = wbMap;
  db.grounds = fishingIndex(db);
  db.fishName = (f) => canon.get(fishKey(f)) || f;
  return db;
}

function tokens() {
  return norm(S.q).split(/[\s,]+/).filter(Boolean);
}

function postPasses(p, s, toks, skip) {
  if (fishSpot && !p.species.includes(openFish)) return false;
  if (S.tab === "builds" && !matchesBuildPost(p)) return false;
  if (skip !== "fish" && S.fish.length && !p.species.some((f) => S.fish.includes(f))) return false;
  if (skip !== "flags" && S.flags.length && !p.flags.some((f) => S.flags.includes(f))) return false;
  if (skip !== "days" && S.days && p._ts < Date.now() - S.days * DAY) return false;
  if (skip !== "countries" && S.countries?.length && !S.countries.includes(p.country || NO_COUNTRY)) return false;
  if (toks.length) {
    const nt = noteNorm(s.id);
    for (const t of toks) if (!s._t.includes(t) && !p._t.includes(t) && !nt.includes(t)) return false;
  }
  return true;
}

function spotPasses(s, skip) {
  if (fishSpot) {
    if (s.id !== fishSpot.id) return false;
  } else if (skip !== "wbs" && S.wbs.length && !S.wbs.includes(s.waterbody)) return false;
  const lvl = parseInt(S.level, 10);
  if (lvl && s.level && s.level > lvl) return false;
  return true;
}

function postFiltersActive() {
  return S.fish.length || S.flags.length || S.countries?.length || S.days || S.q.trim();
}

const noteNormCache = new Map();
function noteNorm(id) {
  const t = notes[id]?.t;
  if (!t) return "";
  let n = noteNormCache.get(t);
  if (n === undefined) noteNormCache.set(t, (n = norm(t)));
  return n;
}

function setNote(id, text) {
  text = text.trim();
  if (text) notes[id] = { t: text, ts: Date.now() };
  else delete notes[id];
  lsSet("fp.notes", JSON.stringify(notes));
}

function hotScore(posts, now) {
  return activity(posts, now).score;
}

function isStale(s) {
  return Date.now() - (s.posts[0]?._ts || 0) > STALE;
}

function partRank(posts) {
  const c = new Map();
  for (const p of posts) for (const x of p._parts) c.set(x, (c.get(x) || 0) + 1);
  return [...c.entries()].sort((a, b) => b[1] - a[1]);
}

function topPartText(posts) {
  const r = partRank(posts);
  if (!r.length) return null;
  const best = r.filter(([, n]) => n >= r[0][1] * 0.75).slice(0, 2).map(([k]) => TOD_NAME[k]);
  return best.join(", ");
}

function topValues(posts, key, n = 4) {
  const c = new Map();
  for (const p of posts) {
    const v = p.values[key]?.text;
    if (v) c.set(v, (c.get(v) || 0) + 1);
  }
  return [...c.entries()].sort((a, b) => b[1] - a[1]).slice(0, n);
}

function fishStatsHtml(name, items) {
  if (!items.length) return "";
  const posts = items.map((i) => i.p);
  const byWb = new Map();
  for (const { s } of items) byWb.set(s.waterbody, (byWb.get(s.waterbody) || 0) + 1);
  const wbs = [...byWb.entries()].sort((a, b) => b[1] - a[1]).slice(0, 8);
  const block = (title, rows, fmt = (v) => esc(v)) => rows.length
    ? `<div class="fs-col"><h4>${title}</h4><ol>${rows.map(([v, k]) => `<li><span>${fmt(v)}</span><span class="n">${k}</span></li>`).join("")}</ol></div>`
    : "";
  const wbBlock = wbs.length > 1 || !S.wbs.length
    ? `<div class="fs-col"><h4>Водоёмы</h4><ol>${wbs.map(([w, k]) => `<li><button class="linkbtn" data-fishwb="${esc(w)}" data-fishname="${esc(name)}">${esc(DB.wbMap[w]?.name || w)}</button><span class="n">${k}</span></li>`).join("")}</ol></div>`
    : "";
  const cols = wbBlock + block("Наживка", topValues(posts, "bait")) + block("Клипса", topValues(posts, "clip"), (v) => esc(v) + " м") +
    block("Глубина", topValues(posts, "depth")) + block("Скорость", topValues(posts, "speed")) + block("Снасть", topValues(posts, "method", 3));
  if (!cols) return "";
  return `<details class="fstats" ${openFish ? "" : "open"}>
    <summary>Сводка по рыбе</summary>
    <div class="fs-cols">${cols}</div>
  </details>`;
}

function shareText(s, posts, single) {
  const v = (k) => (single ? posts[0].values[k]?.text : mostCommon(posts, k)) || null;
  const where = s.coord || (s.isArea && s.label !== "unlocated" ? "кв. " + s.label : "");
  const sq = v("square") || s.square;
  const lines = [`📍 ${s.waterbodyName}${where ? " " + where : ""}${s.coord && sq ? ` (кв. ${sq})` : ""}`];
  const fish = speciesRank(posts).slice(0, 5).map(([f]) => f).join(", ");
  if (fish) lines.push("🐟 " + fish);
  const facts = [["клипса", v("clip") && v("clip") + " м"], ["глубина", v("depth")], ["скорость", v("speed")], ["проводка", v("retrieve")]]
    .filter(([, x]) => x).map(([k, x]) => `${k} ${x}`);
  if (facts.length) lines.push("📏 " + facts.join(" · "));
  const rig = [["", v("method")], ["оснастка", v("rig")], ["наживка", v("bait")], ["дип", v("dip")], ["поводок", v("leader")], ["крючок", v("hook")]]
    .filter(([, x]) => x).map(([k, x]) => (k ? `${k}: ${x}` : x));
  if (rig.length) lines.push("🎣 " + rig.join(" · "));
  const time = single ? (v("catchtime") || v("gametime") || topPartText(posts)) : topPartText(posts);
  if (time) lines.push("⏰ " + time);
  const ts = posts[0]?._ts;
  lines.push(single ? `📅 пост от ${ts ? new Date(ts).toLocaleDateString("ru-RU") : "—"}` : `📅 ${posts.length} ${plural(posts.length, "пост", "поста", "постов")}, последний ${when(ts) || "—"}`);
  return lines.join("\n");
}

function matchSpot(s, toks, skip) {
  if (!spotPasses(s, skip)) return null;
  const posts = s.posts.filter((p) => postPasses(p, s, toks, skip));
  if (!posts.length && S.tab === "builds") return null;
  if (!posts.length && (postFiltersActive() || !s.posts.length)) {
    if (!s.posts.length && !postFiltersActive()) return [];
    return null;
  }
  return posts;
}

function compute() {
  const toks = tokens();
  const res = [];
  for (const s of DB.spots) {
    const m = matchSpot(s, toks);
    if (m) res.push({ s, posts: m });
  }
  const last = (r) => (r.posts[0]?._ts || 0);
  const now = Date.now();
  if (S.sort === "hot") for (const r of res) r.hot = hotScore(r.posts.length ? r.posts : r.s.posts, now);
  const cmp = {
    hot: (a, b) => b.hot - a.hot || last(b) - last(a),
    recent: (a, b) => last(b) - last(a),
    posts: (a, b) => b.posts.length - a.posts.length || last(b) - last(a),
    level: (a, b) => (a.s.level || 0) - (b.s.level || 0) || a.s.waterbodyName.localeCompare(b.s.waterbodyName) || last(b) - last(a),
    name: (a, b) => a.s.waterbodyName.localeCompare(b.s.waterbodyName, "ru") ||
      (a.s.x ?? Infinity) - (b.s.x ?? Infinity) || (a.s.y ?? Infinity) - (b.s.y ?? Infinity) ||
      a.s.label.localeCompare(b.s.label, "ru", { numeric: true }),
  }[S.sort] || ((a, b) => last(b) - last(a));
  res.sort(cmp);
  return res;
}

function facet(skip, keyFn) {
  const toks = tokens();
  const counts = new Map();
  for (const s of DB.spots) {
    const m = matchSpot(s, toks, skip);
    if (!m) continue;
    for (const k of new Set(keyFn(s, m))) counts.set(k, (counts.get(k) || 0) + 1);
  }
  return counts;
}

function mostCommon(posts, key) {
  const c = new Map();
  for (const p of posts) {
    const v = p.values[key]?.text;
    if (v) c.set(v, (c.get(v) || 0) + 1);
  }
  let best = null, n = 0;
  for (const [k, v] of c) if (v > n) { best = k; n = v; }
  return best;
}

function speciesRank(posts) {
  const c = new Map();
  for (const p of posts) for (const f of p.species) c.set(f, (c.get(f) || 0) + 1);
  return [...c.entries()].sort((a, b) => b[1] - a[1]);
}

function flagsOf(posts) {
  return [...new Set(posts.flatMap((p) => p.flags).filter(visibleFlag))];
}

function when(ts) {
  if (!ts) return "";
  const d = new Date(ts);
  const diff = Date.now() - ts;
  if (diff < 3600000) return Math.max(1, Math.round(diff / 60000)) + " мин назад";
  if (diff < DAY) return Math.round(diff / 3600000) + " ч назад";
  const opts = { day: "numeric", month: "short" };
  if (d.getFullYear() !== new Date().getFullYear()) opts.year = "numeric";
  return d.toLocaleDateString("ru-RU", opts);
}

function img(path) {
  return !path ? "" : photoRigs.url(path) || (/^https?:/.test(path) ? path : SRC + path);
}

function highlight(text, toks) {
  let h = esc(text);
  for (const t of toks) {
    if (t.length < 2) continue;
    const re = new RegExp("(" + t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&").replace(/е/g, "[её]") + ")", "gi");
    h = h.replace(re, "<mark>$1</mark>");
  }
  return h;
}

function save() {
  lsSet("fp.filters", JSON.stringify(S));
}

function toast(msg, ms = 2500) {
  const t = $("#postView").open ? $("#postView .toast") : $("#grounds").open ? $("#grounds .toast") : $("#toast");
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toast._t);
  if (ms) toast._t = setTimeout(() => (t.hidden = true), ms);
}

function showEmpty(title, text) {
  const e = $("#empty");
  e.innerHTML = `<b>${esc(title)}</b>${text}`;
  e.hidden = false;
}

function buildStatic() {
  $("#q").value = S.q;
  $("#lvl").value = S.level;
  $("#sort").value = S.sort;
  $("#cafeSort").value = S.cafeSort;
}

const PERIODS = [[1, "Сутки"], [3, "3 дня"], [7, "Неделя"], [14, "2 недели"], [0, "Всё время"]];

function renderFacets() {
  const cafe = S.tab === "cafe";
  const period = !cafe && S.days && PERIODS.find(([d]) => d === S.days);
  $("#toggleFilters").textContent = period ? "Фильтры · " + period[1] : "Фильтры";
  $("#period").closest("section").hidden = cafe;
  $("#countryList").closest("section").hidden = cafe;
  if (cafe || !DB) return;
  const now = Date.now();
  const dayCounts = facet("days", (s, posts) => {
    const newest = Math.max(0, ...posts.map((p) => p._ts));
    return PERIODS.filter(([d]) => !d || newest >= now - d * DAY).map(([d]) => d);
  });
  $("#period").innerHTML = PERIODS
    .map(([d, name]) => `<button class="chip ${S.days === d ? "on" : ""}" data-v="${d}" title="${d ? `Точки, где были посты за ${name.toLowerCase()}` : "Без ограничения по дате"}">${name} <span class="n">${dayCounts.get(d) || 0}</span></button>`)
    .join("");
  const fishCounts = facet("fish", (s, posts) => posts.flatMap((p) => p.species));
  if (S.tab === "builds") {
    for (const w of DB.waterbodies) {
      if (!spotPasses({waterbody: w.slug, level: w.level})) continue;
      for (const {fish} of waterGuides(w.slug, true)) {
        if (fish) fishCounts.set(fish, (fishCounts.get(fish) || 0) + 1);
      }
    }
  }
  renderFishList(fishCounts);
  renderCountries();
}

function renderFishList(fishCounts) {
  const all = new Set([...fishCounts.keys(), ...S.fish]);
  const fq = fishSpelling(fishQuery);
  const list = [...all]
    .filter((f) => !fq || fishKey(f).includes(fq) || fishKey(f) === fishKey(fq))
    .sort((a, b) => a.localeCompare(b, "ru"));
  $("#fishList").innerHTML =
    list.map((f) => `<label class="chk"><input type="checkbox" data-fish="${esc(f)}" ${S.fish.includes(f) ? "checked" : ""}> ${esc(f)} <span class="n">${fishCounts.get(f) || 0}</span></label>`).join("") ||
    '<div class="muted">Ничего не найдено</div>';
}

function renderCountries() {
  const cCounts = facet("countries", (s, posts) => posts.map((p) => p.country || NO_COUNTRY));
  const cInfo = new Map([[NO_COUNTRY, [cc(NO_COUNTRY), "Не указана (rf4-map)"]]]);
  for (const s of DB.spots) for (const p of s.posts) if (p.country && !cInfo.has(p.country)) cInfo.set(p.country, [cc(p.country), p.countryName || p.country]);
  const cList = [...new Set([...cCounts.keys(), ...(S.countries || [])])]
    .sort((a, b) => (a === NO_COUNTRY) - (b === NO_COUNTRY) || (cCounts.get(b) || 0) - (cCounts.get(a) || 0));
  $("#countryList").innerHTML = cList
    .map((c) => { const [fl, name] = cInfo.get(c) || ["🌍", c];
      return `<button class="chip ${S.countries?.includes(c) ? "on" : ""}" data-country="${esc(c)}">${fl}${esc(name)} <span class="n">${cCounts.get(c) || 0}</span></button>`; })
    .join("");
  COUNTRY_INFO = cInfo;
}

let COUNTRY_INFO = new Map();
function renderActive() {
  const chips = [];
  for (const f of S.fish) chips.push(["fish", f, f]);
  if (S.tab !== "cafe") {
    for (const f of S.flags) chips.push(["flags", f, f]);
    for (const c of S.countries || []) chips.push(["countries", c, (COUNTRY_INFO.get(c) || ["", c])[1]]);
  }
  const spot = fishSpot ? `<button type="button" class="chip on" data-clear-spot title="Показать все точки по этой рыбе (Esc)">${esc(fishSpot.waterbodyName)} · ${esc(fishSpot.coord)} ✕</button>` : "";
  $("#active").innerHTML = spot + chips.map(([k, v, l]) => `<button class="chip on" data-rm="${k}" data-v="${esc(v)}">${esc(l)} ✕</button>`).join("");
}

function card({ s, posts }) {
  const use = posts.length ? posts : s.posts;
  const label = postLocation(s);
  const latest = use[0]?._ts;
  const stale = isStale(s);
  const fish = speciesRank(use).map(([name, count]) =>
    `<span title="${count} ${plural(count, "пост", "поста", "постов")}">${esc(name)}</span>`);
  const names = fish.slice(0, 6).join(" · ") || '<span class="muted">Рыба не указана</span>';
  const rest = fish.length > 6
    ? `<span hidden> · ${fish.slice(6).join(" · ")}</span>
       <button class="fish-more" type="button" aria-expanded="false" data-fishmore="${fish.length}">Показать все (${fish.length})</button>` : "";
  return `<div class="card ${stale ? "stale" : ""}" tabindex="0" role="button" data-id="${esc(s.id)}">
    <div class="thumb">
      <img class="water-cover" loading="lazy" decoding="async" alt="" src="waterbodies/${encodeURIComponent(s.waterbody)}.webp">
      <button class="fav ${favs.has(s.id) ? "on" : ""}" data-fav="${esc(s.id)}" aria-label="В избранное">★</button>
      ${notes[s.id] ? `<span class="notemark" title="${esc("Моя заметка: " + notes[s.id].t)}">📝</span>` : ""}
      <h4>${esc(s.waterbodyName)} <span class="coord">${esc(label)}</span></h4>
    </div>
    <div class="body">
      <div class="fish">${names}${rest}</div>
      <div class="card-rating">${activityBadge(use)}${s.outsideMap ? '<span class="coord-warning">Вне карты</span>' : ""}</div>
      <div class="foot">
        <span>${use.length} ${plural(use.length, "пост", "поста", "постов")}${use.length !== s.posts.length ? ` из ${s.posts.length}` : ""}</span>
        ${latest ? `<time class="${stale ? "stale-note" : ""}" datetime="${new Date(latest).toISOString()}" title="Последний пост по МСК">${postDate.format(latest)} МСК</time>` : '<span>Дата неизвестна</span>'}
      </div>
    </div>
  </div>`;
}

function plural(n, one, few, many) {
  const m10 = n % 10, m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return one;
  if (m10 >= 2 && m10 <= 4 && (m100 < 10 || m100 >= 20)) return few;
  return many;
}

let lastRes = [];
function renderWaterGrid() {
  const counts = new Map();
  const builds = S.tab === "builds";
  const kits = new Map();
  for (const {s, posts} of lastRes) {
    if (builds) {
      if (!kits.has(s.waterbody)) kits.set(s.waterbody, new Set());
      const keys = kits.get(s.waterbody);
      for (const p of posts) keys.add(buildKey(p));
      counts.set(s.waterbody, keys.size);
    } else {
      counts.set(s.waterbody, (counts.get(s.waterbody) || 0) + 1);
    }
  }
  const level = parseInt(S.level, 10) || Infinity;
  const tips = new Map();
  if (builds) for (const w of DB.waterbodies) tips.set(w.slug, waterGuides(w.slug).length);
  const waters = DB.waterbodies.filter(w => (!w.level || w.level <= level) &&
    ((!postFiltersActive() && !(builds && (S.budget || S.buildSource || S.level))) || counts.has(w.slug) || tips.get(w.slug)));
  $("#count").innerHTML = `<b>${waters.length}</b> ${plural(waters.length, "водоём", "водоёма", "водоёмов")}`;
  $("#grid").innerHTML = (builds ? buildOptionsHtml() : "") + waters.map(w => {
    const onlyGuides = builds && S.buildSource === "guide";
    const n = (onlyGuides ? tips : counts).get(w.slug) || 0;
    return `<button type="button" class="water-card" data-water="${esc(w.slug)}">
      <img class="water-cover" src="waterbodies/${encodeURIComponent(w.slug)}.webp" alt="">
      <span class="water-level">${w.level ? esc(w.level) + " ур." : "Любой уровень"}</span>
      ${!onlyGuides && tips.get(w.slug) ? `<span class="water-guides">NEREST · ${tips.get(w.slug)}</span>` : ""}
      <strong>${esc(w.name)}</strong>
      <span class="water-spots">${n} ${onlyGuides ? plural(n, "рекомендация", "рекомендации", "рекомендаций") : builds ? plural(n, "сборка", "сборки", "сборок") : plural(n, "точка", "точки", "точек")}</span>
    </button>`;
  }).join("");
  $("#more").hidden = true;
  if (!waters.length) showEmpty("Водоёмы не найдены", "Попробуйте изменить запрос или сбросить фильтры.");
}

function selectWater(slug) {
  if (slug && slug !== S.wbs[0]) rememberPage();
  if (!slug) {
    while (pageTrail.at(-1)?.tab === S.tab) pageTrail.pop();
  }
  S.wbs = slug ? [slug] : [];
  openBuild = null;
  if (S.tab === "builds") resetBuildFilters();
  openFish = null;
  save();
  render();
  $(S.tab === "cafe" ? "#grid" : "main").scrollTop = 0;
}

function render(keepShown) {
  if (!keepShown) shown = PAGE;
  if (fishSpot) fishSpot = findFishSpot(fishSpot.id);
  const inJournal = S.tab === "journal";
  lastRes = DB && S.tab !== "cafe" && !inJournal ? compute() : [];
  $("#toggleFilters").hidden = inJournal;
  $("#active").hidden = inJournal;
  $("#grid").classList.toggle("journalgrid", inJournal);
  $("#cafeSort").hidden = S.tab !== "cafe";
  if (!inJournal) { renderFacets(); renderActive(); }
  $("#reset").disabled = !(S.wbs.length || S.level || S.fish.length || S.q.trim() ||
    (S.tab !== "cafe" && postFiltersActive()) ||
    (S.tab === "builds" && (S.budget || S.buildSource || BF.rod || BF.model || BF.rig || BF.lead)));
  const tab = S.tab;
  document.querySelectorAll("#tabs [data-tab]").forEach((b) => b.classList.toggle("on", b.dataset.tab === tab));
  const cafeMode = tab === "cafe";
  $("#stamp").hidden = cafeMode || inJournal;
  $("#q").placeholder = inJournal ? "Водоём, рыба, заметка…" : cafeMode ? "Рыба, водоём…" :
    tab === "builds" ? "Рыба, снасть, этап…" : "Рыба, наживка, координаты…";
  $("#cafeRefresh").hidden = !cafeMode || !CAFE;
  $("#cafeWater").hidden = !cafeMode || !DB || !CAFE;
  const buildMode = tab === "builds";
  const waterMode = !inJournal && !cafeMode && !S.wbs.length;
  if (waterMode || !buildMode) openBuild = null;
  if (openBuild && !buildIndex().has(openBuild)) openBuild = null;
  const mapMode = tab === "spots" && S.wbs.length > 0 && S.view === "map";
  const fishMode = tab === "spots" && S.wbs.length > 0 && S.view === "fish";
  const mode = mapMode ? "map" : fishMode ? "fish" : "spots";
  $("#viewSwitch").hidden = tab !== "spots" || !S.wbs.length;
  $("#allWaters").hidden = cafeMode || !S.wbs.length;
  $("#sortBox").hidden = tab !== "spots" || waterMode || mapMode || fishMode;
  document.querySelectorAll("#viewSwitch button").forEach((b) => b.classList.toggle("on", b.dataset.view === mode));
  $("#grid").classList.toggle("watergrid", waterMode);
  $("#grid").classList.toggle("fishgrid", fishMode && !openFish);
  $("#grid").classList.toggle("feed", (fishMode && !!openFish) || (buildMode && !!openBuild));
  $("#grid").classList.toggle("buildgrid", buildMode && !waterMode && !openBuild);
  $("#grid").classList.toggle("mapmode", mapMode);
  const enteringCafe = cafeMode && !$("#grid").classList.contains("cafegrid");
  $("#grid").classList.toggle("cafegrid", cafeMode);
  if (!cafeMode) $("#grid").classList.remove("cafe-single");
  if (!mapMode) { MAP.wb = null; MAP.prevWbs = null; }
  if (!DB && !cafeMode && !inJournal) {
    $("#count").textContent = "";
    $("#grid").innerHTML = "";
    $("#more").hidden = true;
    $("#empty").hidden = false;
    return;
  }
  $("#empty").hidden = true;

  if (cafeMode) {
    if (enteringCafe && CAFE) loadCafe();
    return renderCafe();
  }
  if (inJournal) { $("#more").hidden = true; return journal.render(); }
  if (waterMode) return renderWaterGrid();
  if (mapMode) return renderMap();
  if (fishMode) return openFish ? renderFishPosts() : renderFishGrid();
  if (buildMode) return openBuild ? renderBuildPosts() : renderBuilds();

  $("#count").textContent = DB.wbMap[S.wbs[0]]?.name || "";
  let stats = "";
  if (S.fish.length === 1) {
    const f = S.fish[0];
    const items = [];
    for (const { s, posts } of lastRes) for (const p of posts) if (p.species.includes(f)) items.push({ p, s });
    stats = fishStatsHtml(f, items);
  }
  $("#grid").innerHTML = stats + lastRes.slice(0, shown).map(card).join("");
  $("#more").hidden = lastRes.length <= shown;
  if (!lastRes.length) showEmpty("Ничего не найдено", "Попробуйте убрать часть фильтров или изменить запрос.");
}

let openFish = null;
// Временный отбор внутри ленты. В том числе можно посмотреть точку другого
// водоёма и вернуться к исходному списку без изменения поиска и настроек.
let fishSpot = null;
function findFishSpot(id) {
  if (!id || !openFish || S.tab !== "spots" || S.view !== "fish" || !S.wbs.length) return null;
  return DB?.grounds.get(fishKey(openFish))?.find(row => row.s.id === id)?.s || null;
}

function selectFishSpot(id) {
  const spot = findFishSpot(id);
  if (id && !spot) return toast("Точка больше не доступна для этой рыбы");
  if ($("#grounds").open) $("#grounds").close();
  fishSpot = spot;
  render();
  $("main").scrollTop = 0;
}

/* ---------- кафе ---------- */
let CAFE = null, cafeLoading = false, cafeTimer, cafeDataAt;
const CAFE_DELAY = 75 * 60 * 1000;
// Сокращения из постов и прежние названия из справочника кафе.
// Только точные совпадения, чтобы не смешать близкие виды.
const fishAliases = new Map([
  ["Щука", "Щука обыкновенная"], ["Рак", "Рак речной"],
  ["Дрейссена", "Дрейссена речная"], ["Пескарь", "Пескарь обыкновенный"],
  ["Плотва", "Плотва обыкновенная"], ["Рыба-меч", "Меч-рыба"],
  ["Квольсдорфский линь", "Линь Квольсдорфский"], ["Валёк обыкновенный", "Валёк"],
  ["Краснопёр Угай", "Краснопёр-угай крупночешуйчатый"], ["Сима проходная", "Сима"],
  ["Сиг ладожский чёрный", "Сиг чёрный"], ["Бельдюга живородящая", "Бельдюга европейская"],
  ["Шемая азовская", "Шемая черноморская"],
].map(([alias, name]) => [fishSpelling(alias), name]));
function fishSpelling(f) {
  return norm(f).replace(/э/g, "е").replace(/[\s\-–—]+/g, " ").trim();
}
function fishKey(f) {
  const k = fishSpelling(f);
  return fishAliases.has(k) ? fishSpelling(fishAliases.get(k)) : k;
}
const fishImages = new Map();
async function loadFishImages() {
  const catalog = await fetch("/cafe-fish.json").then(r => r.json()).catch(() => ({}));
  for (const [name, file] of Object.entries(catalog)) {
    const key = fishKey(name);
    if (!fishImages.has(key) || fishSpelling(name) === key) fishImages.set(key, file);
  }
}
const failedFish = new Map();
function cafePicture(name) {
  const file = fishImages.get(fishKey(name));
  if (!file || failedFish.get(file) > Date.now()) return '<span class="cafe-photo" aria-hidden="true">🐟</span>';
  return `<span class="cafe-photo"><img loading="lazy" decoding="async" referrerpolicy="no-referrer"
    alt="" data-asset="/assets/fish/${encodeURIComponent(file)}"></span>`;
}
$("#grid").addEventListener("error", e => {
  if (!e.target.matches(".cafe-photo img")) return;
  failedFish.set(decodeURIComponent(e.target.dataset.asset.split("/").pop()), Date.now() + 60000);
  e.target.parentNode.textContent = "🐟";
}, true);
async function loadCafe() {
  if (cafeLoading) return;
  clearTimeout(cafeTimer);
  cafeLoading = true;
  const previous = CAFE;
  try {
    const r = await fetch("/api/cafe", { cache: "no-store" });
    if (!r.ok) throw Error();
    const data = await r.json();
    if (!Array.isArray(data.groups)) throw Error();
    CAFE = data;
  } catch {
    CAFE = { ...CAFE, groups: CAFE?.groups || [], syncError: "Не удалось получить заказы кафе.",
      refreshIn: 5 };
  } finally { cafeLoading = false; }
  if (S.tab === "cafe") {
    // Сначала планируем следующий запрос, чтобы перерисовка не прервала обновления.
    const delay = Math.min(CAFE.running ? 5 : 15, CAFE.refreshIn || 15);
    cafeTimer = setTimeout(() => { if (S.tab === "cafe") loadCafe(); }, delay * 1000);
    if (!previous || previous.sharedAt !== CAFE.sharedAt || previous.syncError !== CAFE.syncError ||
        CFG.collector) {
      renderCafe();
    } else {
      updateCafeTimers(Date.now() + clockOffset);
    }
  }
}
$("#cafeWater").addEventListener("change", e => selectWater(e.target.value));
setInterval(() => {
  if (S.tab === "cafe" && !document.hidden && CAFE) updateCafeTimers(Date.now() + clockOffset);
}, 1000);
document.addEventListener("visibilitychange", () => {
  if (!document.hidden && S.tab === "cafe") loadCafe();
});

function cafeTime(seconds) {
  return String(Math.floor(seconds / 60)).padStart(2, "0") + ":" + String(seconds % 60).padStart(2, "0");
}

function updateCafeTimers(now) {
  const refresh = $("#cafeRefresh");
  const delayed = cafeDataAt && now - cafeDataAt >= CAFE_DELAY;
  const left = Math.ceil((CAFE.refreshAt - Date.now()) / 1000);
  const status = CAFE.syncError ? "Ошибка обновления" : delayed ? "Сбор задерживается" : "";
  refresh.hidden = !status && CAFE.refreshAt == null;
  refresh.textContent = status
    ? status + (cafeDataAt ? " · " + postDate.format(cafeDataAt) + " МСК" : "")
    : left > 0 ? (CAFE.nextEstimate ? "До сбора ≈ " : "До сбора ") + cafeTime(left) : "Ожидаем сбор";
  for (const timer of document.querySelectorAll(".cafe-timer")) {
    const remaining = Number(timer.dataset.expires) - now;
    if (remaining <= 0) return renderCafe();
    const seconds = Math.max(1, Math.floor(remaining / 1000));
    const minutes = Math.floor(seconds / 60);
    const text = cafeTime(seconds);
    if (timer.textContent === text) continue;
    timer.textContent = text;
    timer.title = `Осталось ${minutes} мин ${seconds % 60} с реального времени`;
    timer.classList.toggle("urgent", minutes < 10);
  }
}

function cafeOrder(order, wb, expired, now) {
  const fish = DB?.fishName(order.fish) || order.fish;
  const [quantity, ...mass] = order.details.split(/\s*·\s*/);
  const requirements = mass.length
    ? `<div>Количество <b>${esc(quantity)}</b></div><div>Масса <b>${esc(mass.join(" · "))}</b></div>`
    : `<div>${esc(order.details || "Условия не указаны")}</div>`;
  return `<article class="cafe-order${expired ? " expired" : ""}">
    ${wb ? `<img class="cafe-scene" alt="" loading="lazy" src="waterbodies/${encodeURIComponent(wb.slug)}.webp">` : ""}
    ${cafePicture(fish)}
    <h3 class="cafe-name">${esc(fish)}</h3>
    <div class="cafe-deadline">${expired
      ? '<span class="cafe-expired">Истёк</span>'
      : `<span class="cafe-timer" data-expires="${esc(order.expires)}"></span>`}</div>
    <div class="cafe-terms">${requirements}</div>
    <div class="cafe-price" title="Награда в серебре">
      <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
        <ellipse cx="9" cy="5" rx="7" ry="3"/><path d="M2 5v8c0 1.6 3.1 3 7 3M2 9c0 1.6 3.1 3 7 3m7-7v4"/>
        <ellipse cx="15.5" cy="13" rx="6.5" ry="3"/><path d="M9 13v5c0 4 13 4 13 0v-5"/>
      </svg><b>${esc(order.price)}</b>
    </div>
    ${orderActions(order, wb, expired, now)}
  </article>`;
}

function cafeSilver(price) {
  const value = parseFloat(String(price).replace(/\s/g, "").replace(",", "."));
  return Number.isFinite(value) ? value : Infinity;
}

function cafeGroup(group, wb, orders, active, now) {
  const capacity = ["оз. Лосиное", "Норвежское море"].includes(group.name) ? 8 : 10;
  const columns = Math.max(capacity, group.orders.length);
  const level = wb?.level ? `${esc(wb.level)} ур. · ` : "";
  return `<section class="cafe-group" aria-label="${esc(group.name)}" style="--orders: ${columns}">
    <header class="cafe-heading" title="Данные от ${postDate.format(group.at)} МСК">
      ${wb ? `<img alt="" src="waterbodies/${encodeURIComponent(wb.slug)}.webp">` : ""}
      <div>
        <h2>${esc(group.name)}</h2>
        <span>${level}Активно ${active} из ${group.orders.length}</span>
      </div>
    </header>
    <div class="cafe-orders">
      ${orders.map(o => cafeOrder(o, wb, o.expires <= now, now)).join("")}
    </div>
  </section>`;
}

function renderCafe() {
  $("#more").hidden = true;
  if (!CAFE) {
    $("#count").textContent = "Заказы кафе";
    $("#fishList").innerHTML = "";
    $("#grid").innerHTML = '<p class="muted">Загружаю заказы…</p>';
    loadCafe();
    return;
  }
  const shortName = s => norm(s).trim().replace(/^(?:(?:оз|р|м)\.|озеро|река)\s+/, "").replace(/ оз\.$/, " озеро");
  const waters = (DB?.waterbodies || []).filter(w => w.slug !== "bear");
  const selected = waters.find(w => w.slug === S.wbs[0]);
  const byName = new Map(waters.map(w => [shortName(w.name), w]));
  const groups = new Map(CAFE.groups.map(g => [shortName(g.name), g]));
  const ordered = [...byName.keys(), ...[...groups.keys()].filter(name => !byName.has(name))];
  const wbCounts = new Map(), fishCounts = new Map();
  const selectedFish = new Map(S.fish.map(f => [fishKey(f), f]));
  const level = parseInt(S.level, 10) || Infinity;
  const query = norm(S.q).trim();
  $("#cafeSort").value = S.cafeSort;
  const now = Date.now() + clockOffset;
  let total = 0, html = "";
  for (const name of ordered) {
    const g = groups.get(name);
    const wb = byName.get(name);
    if (!g || name === "штрафной пруд" || name === "медвежье" || wb?.level > level) continue;
    const inWater = !selected || selected === wb;
    const orders = [];
    let active = 0;
    for (const o of g.orders) {
      // При задержке общей базы сохраняем весь ряд, но поиск и счётчики учитывают только действующие заказы.
      if (o.expires <= now) {
        if (inWater && !query && !selectedFish.size) orders.push(o);
        continue;
      }
      const key = fishKey(o.fish);
      const fish = selectedFish.get(key) || DB?.fishName(o.fish) || o.fish;
      if (!norm([g.name, fish, o.fish, o.details].join(" ")).includes(query)) continue;
      if (inWater) fishCounts.set(fish, (fishCounts.get(fish) || 0) + 1);
      if (selectedFish.size && !selectedFish.has(key)) continue;
      if (wb) wbCounts.set(wb.slug, (wbCounts.get(wb.slug) || 0) + 1);
      if (inWater) {
        orders.push(o);
        active++;
      }
    }
    if (!orders.length) continue;
    sortOrders(orders, wb, now);
    total += active;
    html += cafeGroup(g, wb, orders, active, now);
  }
  if (DB) {
    const picker = $("#cafeWater");
    picker.hidden = false;
    picker.innerHTML = '<option value="">Все водоёмы</option>' + waters.map(w =>
      `<option value="${esc(w.slug)}">${w.level ? esc(w.level) + " ур. · " : ""}${esc(w.name)} (${wbCounts.get(w.slug) || 0})</option>`
    ).join("");
    picker.value = selected?.slug || "";
  }
  renderFishList(fishCounts);
  const group = selected && groups.get(shortName(selected.name));
  cafeDataAt = group?.at || CAFE.sharedAt;
  $("#count").textContent = total + " " + plural(total, "заказ", "заказа", "заказов");
  $("#cafeRefresh").title = [CAFE.syncError, cafeDataAt && "Заказы от " + postDate.format(cafeDataAt) + " МСК",
    CAFE.refreshAt && "Следующий сбор — ориентировочно через час. Запуск может задержаться"].filter(Boolean).join(" · ");
  const controls = CFG.collector ? `<div class="cafe-box">
    <button class="btn primary" data-cafeopen ${CAFE.running ? "disabled" : ""}>Открыть кафе ФармТрофа</button>
    <button class="btn ghost" data-cafecollect ${CAFE.running ? "disabled" : ""}>${CAFE.running ? "Собираю заказы…" : "Собрать все водоёмы"}</button>
    <p>${CAFE.running ? "Оставьте окно кафе открытым. Водоёмы переключаются автоматически." :
      CAFE.sharedAt ? "Общие заказы от " + new Date(CAFE.sharedAt).toLocaleString("ru-RU") + "." :
      "Проверяю общую базу кафе. Для ручного сбора войдите на ФармТроф."}</p>
    ${CAFE.error ? `<p role="alert">${esc(CAFE.error)}</p>` : ""}</div>` : "";
  const empty = selected && !group ? "Для этого водоёма пока нет данных о заказах." :
    group?.orders.length && group.orders.every(o => o.expires <= now) ? "Срок всех заказов на этом водоёме истёк." :
    selected && !group.orders.length ? "На этом водоёме пока нет заказов." :
    S.fish.length || S.level || query ? "По выбранным фильтрам заказов нет." :
    CAFE.sharedAt ? "Срок всех опубликованных заказов истёк. Ожидаем новые данные." : "Ожидаем обновления общей базы кафе.";
  const content = controls + (html || `<p class="muted">${esc(CAFE.error || empty)}</p>`);
  const grid = $("#grid");
  grid.classList.toggle("cafe-single", !!selected && !!html);
  if (grid.cafeHtml !== content || grid.firstChild !== grid.cafeFirst) {
    grid.innerHTML = content;
    grid.cafeHtml = content;
    grid.cafeFirst = grid.firstChild;
  }
  updateCafeTimers(now);
}

/* ---------- сборки: что работает на водоёме ---------- */
let openBuild = null;
const vtext = (p, k) => (p.values[k]?.text || "").trim();
const buildKeys = new WeakMap();
const detailKeys = [...RIG_DETAILS, ...BAIT_KEYS];

function rigPhotoIndex(p, rod = p.rod) {
  if (!rod || !p.media) return -1;
  if (rod.photoHash) {
    const target = norm(rod.photoHash);
    return p.media.findIndex(url => norm(url).match(/\/([a-f0-9]{64})\.[a-z]+(?:[?#]|$)/)?.[1] === target);
  }
  return Number.isInteger(rod.photo) && rod.photo >= 0 && p.media[rod.photo] ? rod.photo : -1;
}

function chooseRig(p, first, second) {
  // Индекс может измениться при правке поста. Не показываем сборку с удалённого снимка.
  let best, score = -1;
  for (const rod of [first, second]) {
    if (!rod) continue;
    const photo = rigPhotoIndex(p, rod);
    if (rod.photoHash && photo < 0) continue;
    // Сначала пара на одном снимке, затем пара с дополнением из текста этого поста.
    const name = gear.clean(rod.name), reel = gear.clean(rod.reel);
    const pair = (name || gear.clean(vtext(p, "rod"))) && (reel || gear.clean(vtext(p, "reel")));
    const parts = Object.entries(rod).filter(([k, v]) =>
      !["photo", "photoHash", "test", "type"].includes(k) && (Array.isArray(v) ? v.length : gear.clean(v))).length;
    const rank = (name && reel ? 100 : pair ? 50 : 0) + parts * 2 + Number(!!rod.photoHash);
    if (rank > score) {
      score = rank;
      best = photo >= 0 && photo !== rod.photo ? { ...rod, photo } : rod;
    }
  }
  return best;
}

function setPostRig(p, candidate) {
  const rod = chooseRig(p, p.rod, candidate);
  const changed = rod !== p.rod;
  if (changed) {
    p.rod = rod;
    buildKeys.delete(p);
    gear.invalidate(p);
  }
  const vals = Object.values(p.values).map(v => v.text);
  const equipment = rod ? [rod.name, rod.reel, rod.line, rod.leader, rod.leadcore, rod.hook,
    rod.type, ...detailKeys.map(k => rod[k]), ...(rod.extras || [])] : [];
  p._t = norm([...p.species, p.comment, ...vals, ...p.flags, ...(p.extra || []), ...equipment].join(" "));
  return changed;
}

function sameLure(a, b) {
  const [short, full] = [a, b].map(s => norm(s).trim().replace(/\s+/g, " ").replace(/\s*[-–]\s*/g, "-"))
    .sort((x, y) => x.length - y.length);
  // Сопоставляем без бренда только полную модель с артикулом, не один номер.
  return short === full || (/[a-zа-я]{2}/.test(short) && /\d/.test(short) && full.endsWith(" " + short));
}
function buildDetails(p) {
  const rows = detailKeys.map(k => gear.read(p, k)).filter(row => row.name);
  const lure = rows.find(r => r.kind === "lure");
  if (lure) {
    const models = lure.name.split(/\s+\+\s+/);
    for (const row of rows.filter(r => r.kind === "bait" || r.kind === "lureset")) {
      row.name = row.name.split(/\s+\+\s+/).filter(name => !models.some(m => sameLure(m, name))).join(" + ");
    }
  }
  const seen = new Set(rows.map(r => norm(r.name)));
  for (const value of p.rod?.extras || []) {
    const name = gear.clean(value);
    if (!name || seen.has(norm(name))) continue;
    rows.push({ kind: "extras", name, photo: true });
    seen.add(norm(name));
  }
  return rows.filter(r => r.name);
}

function buildKey(p) {
  if (!buildKeys.has(p)) {
    let key = null;
    if (gear.read(p, "rod").name && gear.read(p, "reel").name) {
      const rows = [...gear.parts(p), ...buildDetails(p)].filter(r => r.name);
      key = JSON.stringify(rows.map(r => [r.kind, norm(r.name), norm(r.note || "")]));
    }
    buildKeys.set(p, key);
  }
  return buildKeys.get(p);
}
const rodModel = p => gear.read(p, "rod").name;
// фильтры сборок: удочка (вид ловли), оснастка, прочность поводка
const ROD_NAME = {
  "Спиннинговая ловля": "Спиннинг", "Поплавочная ловля": "Поплавок", "Доночная ловля": "Донка / фидер / карп",
  "Донная ловля": "Донка / фидер / карп", "Морская ловля в отвес": "Морская в отвес",
};
const LEAD = [["0-5", "до 5 кг", 0, 5], ["5-10", "5–10 кг", 5, 10], ["10-20", "10–20 кг", 10, 20], ["20-40", "20–40 кг", 20, 40], ["40-", "от 40 кг", 40, Infinity]];
let BF = { rod: "", model: "", rig: "", lead: "" };
try { BF = { ...BF, ...JSON.parse(localStorage.getItem("fp.bfilter") || "{}") }; } catch {}
function resetBuildFilters() {
  BF = { rod: "", model: "", rig: "", lead: "" };
  try { localStorage.removeItem("fp.bfilter"); } catch {}
}
function matchesBuildPost(p) {
  if (S.buildSource === "guide" || !buildKey(p)) return false;
  const {price, level} = gear.requirements(p);
  if (S.budget && (price == null || price > Number(S.budget))) return false;
  return !S.level || level <= Number(S.level);
}

function buildOptionsHtml() {
  const choices = [["", "Все"], ["guide", "NEREST"], ["posts", "Игроки"]];
  const buttons = choices.map(([key, name]) => {
    const active = (S.buildSource || "") === key;
    return `<button type="button" class="${active ? "on" : ""}" data-build-source="${key}" aria-pressed="${active}">${name}</button>`;
  }).join("");
  const caption = [S.fish.length ? "Рыба · " + S.fish.length : "Рыба", S.level ? esc(S.level) + " ур." : "уровень"];
  return `<div class="build-options">
    <div role="group" aria-label="Источник сборок" class="seg">${buttons}</div>
    <button class="btn ghost" data-build-filters aria-haspopup="dialog" type="button">${caption.join(" · ")}</button>
    <form class="build-budget">
      <label for="gearBudget">Бюджет до</label>
      <input id="gearBudget" type="number" step="0.01" min="0.01" inputmode="decimal" placeholder="любой" value="${esc(S.budget || "")}">
      <span>серебра</span>
      <button class="btn" type="submit">Применить</button>
      ${S.budget ? '<button class="linkbtn" type="button" data-clear-budget>Сбросить</button>' : ""}
    </form>
    ${S.budget ? '<small>Для расчёта нужны цены удилища и катушки. Если указаны леска, поводок, лидкор или крючок, их цены тоже учитываются. Для NEREST берётся цена гайда.</small>' : ""}
    ${S.days && S.buildSource !== "guide" ? '<small>Период ограничивает только посты игроков. <button class="linkbtn" type="button" data-all-period>Показать за всё время</button></small>' : ""}
    ${S.buildSource === "posts" ? '<small>Откройте пост в «Точках», чтобы FishPoint прочитал снасти с фотографий. Сборка появится здесь, когда будут известны удилище и катушка.</small>' : ""}
  </div>`;
}

function changeBuildOptions(patch) {
  Object.assign(S, patch);
  openBuild = null;
  save();
  render();
}

$("#grid").addEventListener("submit", e => {
  if (!e.target.matches(".build-budget")) return;
  e.preventDefault();
  changeBuildOptions({ budget: $("#gearBudget").value });
});
$("#grid").addEventListener("click", e => {
  const source = e.target.closest("[data-build-source]");
  if (source) {
    resetBuildFilters();
    changeBuildOptions({ buildSource: source.dataset.buildSource });
  } else if (e.target.closest("[data-clear-budget]")) {
    changeBuildOptions({ budget: "" });
  } else if (e.target.closest("[data-all-period]")) {
    changeBuildOptions({ days: 0 });
  } else if (e.target.closest("[data-build-filters]")) {
    $("#filters").showModal();
    $("#fishQ").focus();
  }
});
const ROD_METHOD = {
  "Маховое": "Маховая ловля", "Матчевое": "Матчевая ловля", "Болонское": "Болонская ловля",
  "Карповое": "Карповая ловля", "Джерковое": "Джерковая ловля", "Кастинговое": "Кастинг",
  "Пилкерное": "Пилкерная ловля", "Морское донное": "Морская донная ловля",
  "Сподовое": "Сподовое удилище", "Маркерное": "Маркерное удилище",
};
function buildMethod(p) {
  const type = gear.match("rod", rodModel(p) || "")?.rodType || p.rod?.type;
  return ROD_METHOD[type] || type || vtext(p, "method") || "Вид ловли не указан";
}
function methodGroup(title) {
  if (["Фидер", "Пикер", "Карповая ловля", "Сподовое удилище", "Маркерное удилище"].includes(title)) return "Донка / фидер / карп";
  if (["Маховая ловля", "Матчевая ловля", "Болонская ловля"].includes(title)) return "Поплавок";
  if (["Кастинг", "Джерковая ловля", "Троллинг"].includes(title)) return "Спиннинг";
  if (title === "Пилкерная ловля") return "Морская в отвес";
  return ROD_NAME[title] || title;
}
const rodOf = p => methodGroup(vtext(p, "method") || buildMethod(p));
const rigOf = p => gear.read(p, "rig").name;
function leadKg(p) {
  const {name, note} = gear.read(p, "leader");
  const t = [name, note].filter(Boolean).join(" ");
  const m = t.match(/([\d]+(?:[.,]\d+)?)\s*кг/) || t.match(/^([\d]+(?:[.,]\d+)?)$/);
  return m ? parseFloat(m[1].replace(",", ".")) : null;
}
const leadBucket = (p) => { const kg = leadKg(p); return kg == null ? "" : LEAD.find(([, , a, b]) => kg >= a && kg < b)[0]; };
function buildPasses(p, skip) {
  if (skip !== "rod" && BF.rod && rodOf(p) !== BF.rod) return false;
  if (skip !== "model" && BF.model && rodModel(p) !== BF.model) return false;
  if (skip !== "rig" && BF.rig && rigOf(p) !== BF.rig) return false;
  if (skip !== "lead" && BF.lead && leadBucket(p) !== BF.lead) return false;
  return true;
}
function buildFacet(skip, fn) {
  const groups = new Map();
  function count(key, id) {
    if (!key) return;
    if (!groups.has(key)) groups.set(key, new Set());
    groups.get(key).add(id);
  }
  for (const { posts } of lastRes) for (const p of posts) {
    if (!buildKey(p) || !buildPasses(p, skip)) continue;
    count(fn(p), buildKey(p));
  }
  if (skip === "rod" || skip === "model") {
    for (const g of waterGuides(S.wbs[0], false, skip)) {
      count(skip === "rod" ? methodGroup(g.title) : gear.match("rod", g.rod)?.name || g.rod, g.id);
    }
  }
  return new Map([...groups].map(([key, ids]) => [key, ids.size]));
}
function buildFilterHtml() {
  const chip = (k, v, label, n, title = "") =>
    `<button class="chip ${BF[k] === v ? "on" : ""}" data-bf="${k}" data-v="${esc(v)}"${title ? ` title="${esc(title)}"` : ""}>${esc(label)} <span class="n">${n}</span></button>`;
  const rods = [...buildFacet("rod", rodOf)].sort((a, b) => b[1] - a[1]);
  const rigs = [...buildFacet("rig", rigOf)].sort((a, b) => b[1] - a[1]);
  const models = [...buildFacet("model", rodModel)].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  const leads = buildFacet("lead", leadBucket);
  const row = (title, items, k) => items.length || BF[k]
    ? `<div class="bf-row"><span class="bf-h">${title}</span><div class="chips">${chip(k, "", "Все", "", "Сбросить")}${items.join("")}</div></div>` : "";
  const active = [BF.rod, BF.model, BF.rig, BF.lead].filter(Boolean).length;
  return `<details class="bfilters" ${active || BF.modelAll ? "open" : ""}><summary>Фильтры снастей${active ? " · " + active : ""}</summary>
    ${row("Вид ловли", rods.map(([v, n]) => chip("rod", v, v, n)), "rod")}
    ${row("Удилище", models.slice(0, BF.modelAll ? models.length : 12).map(([v, n]) => chip("model", v, v, n))
      .concat(models.length > 12 && !BF.modelAll ? [`<button class="chip ghost" data-bfmore>ещё ${models.length - 12}…</button>`] : []), "model")}
    ${row("Оснастка", rigs.slice(0, 14).map(([v, n]) => chip("rig", v, v, n)), "rig")}
    ${row("Поводок", LEAD.filter(([v]) => leads.get(v) || BF.lead === v).map(([v, name]) => chip("lead", v, name, leads.get(v) || 0, "Прочность поводка: чем мощнее удочка, тем прочнее можно ставить")), "lead")}
  </details>`;
}
function buildIndex() {
  const idx = new Map();
  for (const { s, posts } of lastRes) {
    for (const p of posts) {
      const k = buildKey(p);
      if (!k || !buildPasses(p)) continue;
      let b = idx.get(k);
      if (!b) idx.set(k, (b = { key: k, items: [], spots: new Map() }));
      const item = { p, s };
      b.items.push(item);
      b.spots.set(s.id, (b.spots.get(s.id) || 0) + 1);
      if (!b.latest || p._ts > b.latest.p._ts) b.latest = item;
    }
  }
  return idx;
}
// Сначала самая доступная группа. Внутри неё цены тоже идут по возрастанию.
function byMethodAndPrice(list) {
  const groups = new Map();
  for (const kit of list.sort((a, b) => a.price - b.price)) {
    if (!groups.has(kit.title)) groups.set(kit.title, []);
    groups.get(kit.title).push(kit);
  }
  return [...groups.values()].flat();
}
function sortedBuilds() {
  const list = [...buildIndex().values()];
  for (const b of list) {
    b.title = buildMethod(b.latest.p);
    b.price = gear.price(b.latest.p);
  }
  return byMethodAndPrice(list);
}
function buildTitle(b) {
  return gear.parts(b.latest.p).map(r => r.name).filter(Boolean).slice(0, 2);
}
function detailList(p) {
  const rows = buildDetails(p);
  if (!rows.length) return "";
  return `<dl class="build-details" title="Эти детали не входят в расчёт стоимости">${rows.map(({kind, name, photo, note}) =>
    `<dt>${esc(LABELS[kind])} <span class="gear-source">${photo ? "с фото" : "из поста"}</span></dt>
     <dd>${esc(name)}${note ? `<span class="gear-note">Из поста · ${esc(note)}</span>` : ""}</dd>`
  ).join("")}</dl>`;
}
function buildCard(b) {
  const posts = b.items.map(x => x.p);
  const fish = speciesRank(posts);
  const {p, s} = b.latest;
  const method = buildMethod(p);
  const sources = [...new Set(posts.map(p => p.source === "farmtrof" ? "ФармТроф" : "RF4Map"))].join(" · ");
  const {level, levelsKnown, missing} = gear.requirements(p);
  if (missing.length) return "";
  const availability = levelsKnown ? `от ${level} ур.` : "Уровень не уточнён";
  const photo = rigPhotoIndex(p);
  const link = p.media?.length ? `<button type="button" class="linkbtn" data-post="${esc(p.id)}" data-sid="${esc(s.id)}"
    aria-haspopup="dialog" ${photo >= 0 ? `data-rig-photo="${photo}"` : ""}>${photo >= 0 ? "Фото снасти" : "Фото поста"}</button>` : "";
  const chip = sp => `<button class="chip" data-spot="${esc(sp.id)}" title="Открыть точку">${esc(sp.waterbodyName)} <span class="coord">${esc(sp.coord || (sp.label === "unlocated" ? "без координат" : "кв. " + sp.label))}</span></button>`;
  const others = [...new Map(b.items.filter(x => x.s.coord && x.s.id !== s.id).map(x => [x.s.id, x.s])).values()]
    .sort((a,c) => b.spots.get(c.id) - b.spots.get(a.id));
  const expanded = openBuild === b.key;
  const spots = others.slice(0, expanded ? others.length : 3).map(chip).join("") +
    (!expanded && others.length > 3 ? `<button class="chip" data-morepoints>ещё ${others.length-3}</button>` : "");
  return `<article class="build${expanded ? " open" : ""}" ${expanded ? "" : `data-buildopen="${esc(b.key)}" tabindex="0" role="button"`}>
    <div class="b-spots example-spot">${chip(s)}<span>${esc(sources)}</span>${link}</div>
    <div class="b-sub" title="Уровень снасти по RF4Map">${esc(method)} · ${esc(availability)}</div>
    ${gear.quote(p)}
    ${detailList(p)}
    ${fish.length ? `<div class="b-fish">${fish.slice(0, expanded ? fish.length : 5).map(([f, n]) =>
      `<span class="catch-fish">${cafePicture(f)}<span>${esc(f)}${n > 1 ? ` <span class="n">×${n}</span>` : ""}</span></span>`
    ).join("")}${!expanded && fish.length > 5 ? `<span class="muted">+${fish.length - 5}</span>` : ""}</div>` : '<span class="muted">Рыба не указана</span>'}
    ${spots ? `<div class="b-spots"><span class="other-spots">Другие точки с этой сборкой</span>${spots}</div>` : ""}
    <div class="foot"><span>${b.items.length} ${plural(b.items.length, "пост", "поста", "постов")} · ${b.spots.size} ${plural(b.spots.size, "точка", "точки", "точек")}</span><span>${when(p._ts)}</span></div>
  </article>`;
}
// В NEREST нет поля «водоём». У каждого совета хранится основание подбора.
function waterGuides(slug, skipFish = false, skip = "") {
  // Срок давности, сервер и отметки относятся только к постам игроков.
  if (S.buildSource === "posts" || BF.rig || BF.lead) return [];
  if (S.level && DB.wbMap[slug]?.level > Number(S.level)) return [];
  const query = tokens();
  const result = [];
  for (const [id, reason] of guideCatalog.waters[slug] || []) {
    const kit = guideCatalog.kits[id];
    if (!kit || !gear.clean(kit.rod) || !gear.clean(kit.reel) || (S.budget && kit.price > Number(S.budget))) continue;
    const fish = reason && !["rod", "method"].includes(reason) ? DB.fishName(reason) : "";
    if (!skipFish && S.fish.length && (!fish || !S.fish.includes(fish))) continue;
    const pole = gear.match("rod", kit.rod), reel = gear.match("reel", kit.reel);
    const level = Math.max(kit.level || 0, pole?.level || 0, reel?.level || 0);
    if (S.level && level > Number(S.level)) continue;
    const rod = pole?.name || kit.rod;
    if (skip !== "model" && BF.model && BF.model !== rod && BF.model !== kit.rod) continue;
    if (skip !== "rod" && BF.rod && BF.rod !== methodGroup(kit.title) && BF.rod !== kit.title) continue;
    if (query.length) {
      const text = norm([DB.wbMap[slug]?.name, "NEREST", id, kit.title, kit.stage, rod,
        reel?.name || kit.reel, kit.line, fish].join(" "));
      if (!query.every(t => text.includes(t))) continue;
    }
    result.push({ ...kit, id, reason, fish, level });
  }
  return byMethodAndPrice(result);
}

function guideCards(tips) {
  if (!tips.length) return "";
  return `<div class="b-bar">
    <h3 class="guide-title"><a title="Этап определён FishPoint. Цена комплекта из гайда, цены снастей с RF4Map" href="https://nerest-lab.com/tools/builds" target="_blank" rel="noopener">NEREST · potryasov ↗</a> · ${tips.length}</h3>
  </div>` + tips.map(({id, title, stage, rod, reel, line, price, level, reason, fish}) => {
    const basis = fish ? `По рыбе · ${esc(fish)}` : reason === "rod" ? "По удилищу из постов" :
      reason === "method" ? "По виду ловли" : "Водоём указан в гайде";
    return `<aside class="guide">
      <div class="example-spot b-spots"><b>${esc(title)}</b><span>№ ${esc(id)}${level ? ` · от ${level} ур.` : " · уровень не указан"}</span></div>
      <div class="guide-basis" title="${reason ? "Сборку для водоёма подобрал FishPoint" : "Водоём назван автором NEREST"}">
        ${fish ? cafePicture(fish) : ""}${basis}
      </div>
      <div class="guide-gear">
        ${gear.guideRow("rod", rod)}
        ${gear.guideRow("reel", reel)}
        ${gear.clean(line) ? gear.guideRow("line", line) : ""}
      </div>
      <div class="gear-sum"><span class="guide-stage">${esc(stage)}</span><b title="Цена по гайду NEREST">${price.toLocaleString("ru-RU")} серебра</b></div>
    </aside>`;
  }).join("");
}
function renderBuilds() {
  const list = sortedBuilds();
  const name = DB.wbMap[S.wbs[0]]?.name || S.wbs[0];
  const recommendations = waterGuides(S.wbs[0]);
  $("#count").textContent = name;

  const tips = guideCards(recommendations);
  const heading = list.length ? `<h3 class="b-bar guide-title" title="В названиях с фото возможны ошибки. Учтены известные цены RF4Map">Сборки игроков · ${list.length}</h3>` :
    tips && S.buildSource !== "guide" ? '<p class="b-bar muted">Подходящих сборок игроков нет.</p>' : "";
  $("#grid").innerHTML = buildOptionsHtml() + buildFilterHtml() + tips + heading + list.slice(0, shown).map(buildCard).join("");
  $("#more").hidden = list.length <= shown;
  if (!list.length && !tips) showEmpty("Нет подходящих сборок", "Попробуйте изменить источник, бюджет, уровень или сбросить фильтры.");
}
function renderBuildPosts() {
  const b = buildIndex().get(openBuild);
  if (!b) { openBuild = null; return renderBuilds(); }
  const items = [...b.items].sort((x, y) => y.p._ts - x.p._ts);
  $("#count").innerHTML = `<button class="btn ghost" data-buildback>← Все сборки</button> <b>${esc(buildTitle(b).join(" + "))}</b> · ${items.length} ${plural(items.length, "пост", "поста", "постов")}`;
  $("#grid").innerHTML = buildCard(b) +
    postCards(items.slice(0, shown));
  $("#more").hidden = items.length <= shown;
}

function fishIndex() {
  const idx = new Map();
  for (const { s, posts } of lastRes) {
    for (const p of posts) {
      for (const f of p.species) {
        let r = idx.get(f);
        if (!r) idx.set(f, (r = { name: f, items: [], spots: new Set(), last: 0 }));
        r.items.push({ p, s });
        r.spots.add(s.id);
        if (p._ts > r.last) r.last = p._ts;
      }
    }
  }
  return idx;
}

function renderFishGrid() {
  const list = [...fishIndex().values()].sort((a, b) => a.name.localeCompare(b.name, "ru"));
  $("#count").textContent = DB.wbMap[S.wbs[0]]?.name || "";
  $("#grid").innerHTML = list
    .map((r) => {
      return `<button class="fishcard" data-fishopen="${esc(r.name)}">
        <div class="thumb">
          ${cafePicture(r.name)}
        </div>
        <div class="body">
          <h4>${esc(r.name)}</h4>
          <div class="foot"><span>${r.items.length} ${plural(r.items.length, "пост", "поста", "постов")} · ${r.spots.size} ${plural(r.spots.size, "точка", "точки", "точек")}</span><span>${when(r.last)}</span></div>
        </div>
      </button>`;
    })
    .join("");
  $("#more").hidden = true;
  if (!list.length) showEmpty("Рыбы не найдено", "На выбранном водоёме нет постов под текущие фильтры.");
}

function renderFishPosts() {
  const r = fishIndex().get(openFish);
  const items = r ? [...r.items].sort((a, b) => b.p._ts - a.p._ts) : [];

  $("#count").innerHTML = `<button class="btn ghost" data-fishback>← Все рыбы</button> <b>${esc(openFish)}</b> · ${items.length} ${plural(items.length, "пост", "поста", "постов")}`;
  const wb = DB.wbMap[fishSpot?.waterbody || S.wbs[0]];
  const overview = fishStatsHtml(openFish, items) + groundsButton(wb, openFish, Date.now() + clockOffset);
  $("#grid").innerHTML = `<div class="fish-overview">${overview}</div>` + postCards(items.slice(0, shown));
  $("#more").hidden = items.length <= shown;
  if (!items.length) showEmpty("Постов нет", fishSpot
    ? "На этой точке нет постов по выбранным фильтрам. Проверьте период, сервер и поиск."
    : "Попробуйте снять часть фильтров.");
}

function spotLabel(s) {
  const l = postLocation(s);
  return S.wbs.length > 1 ? `${s.waterbodyName} ${l}` : l;
}

let drawerAll = false;
// рыбы, выбранные в самой карточке точки: фильтр только для её постов
let drawerFish = [], drawerFor = null;
function openSpot(id) {
  const s = DB.spots.find((x) => x.id === id);
  if (!s) return;
  if (drawerFor !== id) { drawerFor = id; drawerFish = []; }
  flushNote();
  const toks = tokens();
  const matched = s.posts.filter((p) => postPasses(p, s, toks));
  const filtered = postFiltersActive() && matched.length && matched.length !== s.posts.length;
  // рыба, выбранная в карточке, показывает все свои посты на точке: числа на кнопках считаются так же
  const posts = drawerFish.length
    ? s.posts.filter((p) => p.species.some((f) => drawerFish.includes(f)))
    : filtered && !drawerAll ? matched : s.posts;
  const ranked = speciesRank(s.posts);
  const pass = [
    ["Квадрат", mostCommon(s.posts, "square") || s.square],
    ["Клипса", mostCommon(s.posts, "clip") && mostCommon(s.posts, "clip") + " м"],
    ["Глубина", mostCommon(s.posts, "depth")],
    ["Скорость", mostCommon(s.posts, "speed")],
    ["Наживка", mostCommon(s.posts, "bait")],
    ["Время", topPartText(s.posts)],
    ["Постов", s.posts.length],
  ].filter(([, v]) => v);
  const label = s.isArea ? (s.label === "unlocated" ? "без координат" : "квадрат " + s.label) : s.label;
  const note = notes[s.id];
  const src = s.url?.includes("rr4farmtrof") ? "ФармТрофе" : "rf4-map.ru";

  $("#dBody").innerHTML = `
    <div class="d-head">
      <h2 id="dTitle">${esc(s.waterbodyName)} <span class="coord">${esc(label)}</span></h2>
      <div class="d-sub">${s.level ? `Доступ с ${s.level} уровня · ` : ""}последний пост ${when(s.posts[0]?._ts) || "—"}</div>
      ${isStale(s) ? `<div class="stale-warn">Нет постов больше полугода.</div>` : ""}
    </div>
    <div class="d-actions">
      ${s.coord ? `<button class="btn primary" data-copy="${esc(s.coord)}">Копировать координаты</button>` : ""}
      <button class="btn" data-share title="Скопировать водоём, координаты, клипсу, глубину, снасть и время одним сообщением для чата">Поделиться</button>
      <button class="btn" data-fav="${esc(s.id)}">${favs.has(s.id) ? "★ В избранном" : "☆ В избранное"}</button>
      ${s.url ? `<a class="btn" href="${esc(s.url)}" target="_blank" rel="noopener">Открыть на ${src} ↗</a>` : ""}
    </div>
    <div class="card-rating">${activityBadge(posts)}${s.outsideMap ? '<span class="coord-warning">Координаты из поста вне карты. Проверьте перед поездкой.</span>' : ""}</div>
    <div class="passport">${pass.map(([k, v]) => `<div><span>${k}</span><b>${esc(v)}</b></div>`).join("")}</div>
    <div class="note">
      <label for="noteTa">Моя заметка <span class="muted">видна только вам</span></label>
      <textarea id="noteTa" rows="2" maxlength="2000" placeholder="Например: проверил 12.12, ночью не клюёт, лучше клипса 22">${esc(note?.t || "")}</textarea>
      <div class="muted note-ts" id="noteTs">${pendingNote?.id === s.id ? "Сохраняем…" : note ? "сохранено " + when(note.ts) : ""}</div>
    </div>
    ${ranked.length ? `<div class="d-fish-h">Рыба на точке</div>
    <div class="d-fish">${ranked.length > 1 ? `<button type="button" class="chip ${drawerFish.length ? "" : "on"}" data-dfish="">Все <span class="n">${s.posts.length}</span></button>` : ""}${ranked.map(([f, n]) => `<button type="button" class="chip ${drawerFish.includes(f) ? "on" : ""}" data-dfish="${esc(f)}">${esc(f)} <span class="n">${n}</span></button>`).join("")}</div>` : ""}
    ${drawerFish.length ? `<p class="muted d-fish-sum">${esc(drawerFish.join(", "))}: ${posts.length} ${plural(posts.length, "пост", "поста", "постов")}</p>` : ""}
    ${filtered && !drawerFish.length ? `<p class="muted">Показаны посты под фильтр: ${matched.length} из ${s.posts.length}. <a href="#" data-all>${drawerAll ? "Только подходящие" : "Показать все"}</a></p>` : ""}
    ${posts.length ? postCards(posts.map(p => ({ p, s }))) : '<p class="muted">Постов нет.</p>'}
  `;
  $("#drawer").hidden = false;
  $("#drawer").dataset.id = id;
  history.replaceState(null, "", "#spot=" + encodeURIComponent(id));
  $("main").style.overflow = "hidden";
}

function postLocation(s) {
  if (!s.label || s.label === "unlocated") return s.coord || "без координат";
  return s.coord || (s.isArea ? "кв. " + s.label : s.label);
}

function postSource(p) {
  const name = p.source === "farmtrof" ? "ФармТроф" : "rf4-map";
  return p.href ? `<a href="${esc(p.href)}" target="_blank" rel="noopener">${name} ↗</a>` : name;
}

function postCards(items) {
  return `<div class="post-grid">${items.map(({p, s}) => postCard(p, s)).join("")}</div>`;
}

function postCard(p, s) {
  const place = postLocation(s);
  const title = p.species.join(", ") || "Рыба не указана";
  const fact = k => k === "rig" ? rigOf(p) : vtext(p, k);
  const facts = ["clip", "depth", "speed", "method", "rig", "bite", "square"]
    .filter(k => fact(k)).slice(0, 2).map(k => {
      const prefix = ["method", "rig"].includes(k) ? "" : LABELS[k] + " ";
      return `<span>${prefix}${esc(fact(k))}${k === "clip" ? " м" : ""}</span>`;
    }).join("");
  const bait = ["bait", "lure", "lureset"].map(k => gear.read(p, k)).find(r => r.name);
  const cover = p.media[0];
  const date = p._ts ? postDate.format(p._ts) : "";
  return `<article class="post-card">
    <div class="post-cover">
      <img loading="lazy" decoding="async" alt="" src="waterbodies/${encodeURIComponent(s.waterbody)}.webp">
      ${cover ? `<img loading="lazy" decoding="async" alt="" data-photo-source="${esc(p.source)}" data-asset="${esc(img(cover))}" onerror="this.hidden=true">` : ""}
      ${p.media.length ? `<span class="photo-count">${p.media.length} фото</span>` : ""}
    </div>
    <div class="post-preview">
      <div class="post-place">
        <button class="post-open" data-post="${esc(p.id)}" data-sid="${esc(s.id)}" aria-haspopup="dialog"
          aria-label="Открыть пост · ${esc(title)} · ${esc(s.waterbodyName)} ${esc(place)} · ${date}">
          ${esc(s.waterbodyName)} <span class="coord">${esc(place)}</span>
        </button>
        ${s.coord ? `<button class="btn ghost sm" data-copy="${esc(s.coord)}" title="Копировать координаты">Копировать</button>` : ""}
      </div>
      <div class="post-species" title="${esc(title)}">${esc(title)}</div>
      ${facts ? `<div class="post-facts">${facts}</div>` : ""}
      ${bait || p.comment ? `<div class="post-snippet">${bait ? `<span class="muted">${LABELS[bait.kind]} </span>${esc(bait.name)}` : esc(p.comment)}</div>` : ""}
      <div class="post-footer">
        <span title="${esc(p.countryName)}">${p.country ? cc(p.country) : ""}${postSource(p)}</span>
        <span title="${date ? date + " МСК" : ""}">${when(p._ts)}</span>
        <button class="linkbtn" data-sharepost="${esc(p.id)}" data-sid="${esc(s.id)}">Поделиться</button>
      </div>
    </div>
  </article>`;
}

function postInfo(p) {
  const fields = POST_KEYS.filter(k => vtext(p, k))
    .map(k => [LABELS[k], vtext(p, k) + (k === "clip" ? " м" : "")]);
  const details = Object.keys(p.values).filter(k => !POST_SECTIONS.has(k) && vtext(p, k))
    .map(k => [LABELS[k] || k, vtext(p, k)]);
  const extraGear = buildDetails(p);
  const bait = Object.fromEntries(extraGear.filter(r => BAIT_KEYS.includes(r.kind))
    .map(r => [r.kind, {text: r.name, photo: r.photo}]));
  if (p.hoursFrom === "comment" && p._parts.length) {
    details.push(["По комментарию", p._parts.map(x => TOD_NAME[x]).join(", ")]);
  }
  const meta = [
    p.country && cc(p.country) + esc(p.countryName || p.country),
    esc(vtext(p, "author")),
    p._ts && postDate.format(p._ts) + " МСК",
    postSource(p),
  ].filter(Boolean);
  return `<div class="post-info">
    <div class="post-heading">
      <small class="muted" data-photo-status role="status" hidden></small>
      <h2 id="postTitle">${esc(p.species.join(", ") || "Рыба не указана")}</h2>
      <div class="post-meta">${meta.map(x => `<span>${x}</span>`).join("")}${p.flags.filter(visibleFlag).map(flagTag).join("")}</div>
    </div>
    ${fields.length ? `<dl class="post-fields">${fields.map(([name, value]) => `<div><dt>${esc(name)}</dt><dd>${esc(value)}</dd></div>`).join("")}</dl>` : ""}
    ${p.comment || p.extra?.length ? `<section class="post-comment">
      ${p.comment ? `<p>${highlight(p.comment, tokens())}</p>` : ""}
      ${(p.extra || []).map(x => `<p>${esc(typeof x === "string" ? x : JSON.stringify(x))}</p>`).join("")}
    </section>` : ""}
    ${rigHtml(p, extraGear)}
    ${ingredientSection("Наживка и дип", BAIT_KEYS, bait)}
    ${ingredientSection("Прикормка", GROUND_KEYS, p.values)}
    ${details.length ? `<details class="rigbox post-details"><summary>Другие параметры ловли</summary>
      <dl>${details.map(([name, value]) => `<dt>${esc(name)}</dt><dd>${esc(value)}</dd>`).join("")}</dl>
    </details>` : ""}
    ${gear.parts(p).some(r => r.name) ? '<button class="btn" data-cost>Стоимость снасти</button>' : ""}
  </div>`;
}

function postGallery(photos, source, index) {
  if (!photos.length) return "";
  return `<section class="post-gallery" aria-label="Снимки поста">
    <button class="photo-main" data-zoom-photo aria-label="Увеличить снимок">
      <img src="${esc(photos[index])}" fetchpriority="high" alt="Снимок недоступен">
    </button>
    ${photos.length > 1 ? `<div class="photo-strip">
      <button data-step="-1" aria-label="Предыдущий снимок">‹</button>
      <div class="photo-thumbs">${photos.map((src, i) => `<button data-photo="${i}" aria-pressed="${i === index}" aria-label="Снимок ${i+1} из ${photos.length}">
        <img data-asset="${esc(src)}" data-photo-source="${esc(source)}" data-gallery-photo alt="${i+1}"></button>`).join("")}</div>
      <button data-step="1" aria-label="Следующий снимок">›</button>
    </div>` : ""}
  </section>`;
}

const postView = $("#postView"), lightbox = $("#lightbox");
let currentPost;
function openPost(sid, pid, showRig = false) {
  const s = DB.spots.find(x => x.id === sid);
  const p = s?.posts.find(x => String(x.id) === pid);
  if (!p) return toast("Пост не найден в текущей базе");
  flushNote();
  const photos = [...new Set(p.media.filter(Boolean).map(img))];
  currentPost = { s, p, photos, index: 0 };
  // Сразу загружаем выбранную снасть, не занимая очередь первым фото поста.
  if (showRig) currentPost.index = Math.max(0, rigGalleryIndex(currentPost));
  postView.innerHTML = `
    <header class="post-bar">
      <form method="dialog"><button class="btn ghost" autofocus>${$("#drawer").hidden ? "← Назад" : "← К точке"}</button></form>
      <strong>${esc(s.waterbodyName)} <span class="coord">${esc(postLocation(s))}</span></strong>
      ${s.coord ? `<button class="btn primary" data-copy="${esc(s.coord)}">Копировать координаты</button>` : ""}
      <button class="btn" data-sharepost>Поделиться</button>
      <form method="dialog"><button class="x" aria-label="Закрыть пост">×</button></form>
    </header>
    <div class="post-layout">${postGallery(photos, p.source, currentPost.index)}${postInfo(p)}</div>
    <div class="toast" role="status" hidden></div>`;
  postView.showModal();
  if (currentPost.index) showPhoto(currentPost.index);
  history.replaceState(null, "", "#" + new URLSearchParams({ spot: sid, post: pid }));
}

function showRigPhoto() {
  const index = rigGalleryIndex(currentPost);
  if (index >= 0) showPhoto(index);
}

function rigGalleryIndex({p, photos}) {
  return photos.indexOf(img(p.media[rigPhotoIndex(p)]));
}

function refreshPostRig(p) {
  if (currentPost?.p === p && postView.open) $(".post-info", postView).outerHTML = postInfo(p);
}

postView.addEventListener("close", () => {
  currentPost = null;
  postView.replaceChildren();
  history.replaceState(null, "", $("#drawer").hidden ? location.pathname : "#spot=" + encodeURIComponent(drawerFor));
});

function openClickedPost(target) {
  const button = target.closest("[data-post]");
  if (!button) return false;
  openPost(button.dataset.sid, button.dataset.post, "rigPhoto" in button.dataset);
  return true;
}

// В магазине RF4Map один вкус бывает у разных товаров. Тип и размер важны для выбора упаковки.
const ingredientCatalog = new Map();
function ingredientKey(name) {
  return norm(name).replace(/pop[\s-]*ups?/g, "popup").replace(/\s+/g, " ").trim();
}

async function loadIngredients() {
  const data = await fetch("/ingredients.json").then(r => r.json()).catch(() => ({}));
  for (const [kind, items] of Object.entries(data)) {
    const index = new Map();
    for (const [name, [brand, hash]] of Object.entries(items)) {
      const key = ingredientKey(name);
      const item = { brand, src: "/assets/gear/" + hash + ".webp" };
      // При совпадении после замены ё на е учитываем исходное написание.
      index.set(key, index.has(key) ? null : item);
      index.set("=" + name, item);
      // На фото перед названием всегда указана марка.
      index.set("=" + brand + " " + name, {brand: "", src: item.src});
    }
    ingredientCatalog.set(kind, index);
  }
}

function ingredientItem(kind, text) {
  let name = text.split("(")[0].trim();
  if (kind === "gbase") name = name.replace(/^Семена (льна|подсолнуха)$/i, "Семя $1");
  const key = ingredientKey(name);
  const lookup = group => {
    const index = ingredientCatalog.get(group);
    return index?.get("=" + name) || index?.get(key);
  };
  if (kind === "bait" || kind === "gadd") {
    if (/иск(?:усственная|\.) кукуруза/i.test(text)) return lookup("corn");
    if (/кормовой пеллетс/i.test(text)) return lookup("gadd");
    if (/пеллетс/i.test(text)) return lookup("pellet");
    if (/бойл|дробл[её]н/i.test(text) || key.includes("popup")) return lookup("boilie");
    if (kind === "gadd" && key === "червь") return lookup("bait");
    if (!lookup(kind) && /\d$/.test(key)) {
      const boilie = lookup("boilie"), pellet = lookup("pellet");
      if (!boilie || !pellet) return boilie || pellet;
    }
  }
  return lookup(kind);
}

function ingredientSection(title, keys, values) {
  const items = [];
  for (const key of keys) {
    const raw = values[key]?.text;
    if (!raw) continue;
    for (const row of raw.split(/\n(?=Вариант \d+:)/)) {
      const variant = row.match(/^(Вариант \d+):\s*/);
      const parts = row.slice(variant?.[0].length || 0).split(/\s+\+\s+/).map(s => s.trim()).filter(Boolean);
      for (const [i, part] of parts.entries()) {
        const text = part.replace(/(\([^()]+)$/, "$1)").replace(/^([^"]*"[^"]+)$/, '$1"');
        const product = ingredientItem(key, text);
        const label = variant?.[1] || (key === "gadd" ? "Добавка" : LABELS[key]) + (parts.length > 1 ? " " + (i + 1) : "");
        const icon = product ? `<img class="ingredient-icon" data-asset="${esc(product.src)}" alt="" referrerpolicy="no-referrer" decoding="async" onerror="this.hidden=true">` : "";
        items.push(`<li data-ingredient="${key}">${icon}<div>
          <small>${esc(label)}${product?.brand ? " · " + esc(product.brand) : ""}${values[key].photo ? " · с фото" : ""}</small>
          <strong>${esc(text)}</strong>
        </div></li>`);
      }
    }
  }
  return items.length ? `<section class="rigbox ingredients"><h4>${title}</h4><ul>${items.join("")}</ul></section>` : "";
}

function rigPart(key, text) {
  if (!["rod", "reel", "line", "leader", "leadcore", "hook"].includes(key)) return esc(text);
  return `<span class="rig-part">${gear.icon(key, gear.match(key, text), text)}${esc(text)}</span>`;
}

function rigSection(title, items) {
  const rows = items.map(({kind, name, note}) => {
    const parts = name.split(/\s+\+\s+/).filter(Boolean);
    const val = parts.length > 1 ? `<ul>${parts.map((x) => `<li>${rigPart(kind, x)}</li>`).join("")}</ul>` : rigPart(kind, name);
    return `<dt>${esc(LABELS[kind])}</dt><dd>${val}${note ? `<span class="gear-note">Из поста · ${esc(note)}</span>` : ""}</dd>`;
  });
  return rows.length ? `<section><h4>${title}</h4><dl>${rows.join("")}</dl></section>` : "";
}

function rigHtml(p, details) {
  const rows = [...gear.parts(p), gear.read(p, "type"), ...details.filter(r => !BAIT_KEYS.includes(r.kind))]
    .filter(r => r.name);
  const button = rigPhotoIndex(p) >= 0 ? '<button class="linkbtn" type="button" data-rig-photo>Показать снимок</button>' : "";
  const title = `<span title="В распознанных названиях возможны ошибки">Снасть с фото</span> ${button}`;
  const html = rigSection(title, rows.filter(r => r.photo)) +
    rigSection(p.rod ? "Из поста" : "Снасть", rows.filter(r => !r.photo));
  return html ? `<aside class="rigbox">${html}</aside>` : "";
}

let noteTimer = null, noteDirty = false, noteChanged = false;
let pendingNote = null;
async function flushNote(leaving = false) {
  clearTimeout(noteTimer);
  const ta = $("#noteTa"), id = $("#drawer").dataset.id;
  if (!ta || !id || !noteDirty) return;
  setNote(id, ta.value);
  noteDirty = false;
  noteChanged = true;
  const ts = $("#noteTs");
  if (ts) ts.textContent = "Сохраняем…";
  const revision = pendingNote = {id, note: notes[id] || null};
  const ok = await pushUser(leaving);
  if (pendingNote !== revision) return;
  if (ok) pendingNote = null;
  if (!noteDirty && $("#drawer").dataset.id === id && $("#noteTs")) {
    $("#noteTs").textContent = ok ? (notes[id] ? "сохранено" : "") : "Ошибка сохранения";
  }
}

function finishEdits() {
  if (!userReady) return;
  if (noteDirty) flushNote(true);
  else if (pendingNote || userTimer) pushUser(true);
}
window.addEventListener("pagehide", finishEdits);
document.addEventListener("visibilitychange", () => { if (document.hidden) finishEdits(); });

function shareSpot(id) {
  const s = DB.spots.find((x) => x.id === id);
  if (!s) return;
  const toks = tokens();
  const matched = s.posts.filter((p) => postPasses(p, s, toks));
  copyText(shareText(s, matched.length ? matched : s.posts, false), "Скопировано для чата");
}

function sharePost(sid, pid) {
  const s = DB.spots.find((x) => x.id === sid);
  const p = s?.posts.find((x) => String(x.id) === pid);
  if (p) copyText(shareText(s, [p], true), "Пост скопирован для чата");
}

function closeDrawer() {
  flushNote();
  if (noteChanged) { noteChanged = false; render(true); }
  $("#drawer").hidden = true;
  drawerAll = false;
  drawerFor = null; drawerFish = [];
  $("main").style.overflow = "";
  history.replaceState(null, "", location.pathname);
}

function toggleFav(id) {
  favs.has(id) ? favs.delete(id) : favs.add(id);
  lsSet("fp.favs", JSON.stringify([...favs]));
}

let CFG = { collector: false };
let dbHistory = [];
try {
  const saved = JSON.parse(localStorage.getItem("fp.dbHistory"));
  if (Array.isArray(saved)) dbHistory = saved.filter(x => x && x.date).slice(0, 10);
} catch {}

function recordDatabase(db) {
  if (!db.generatedAt || dbHistory[0]?.date === db.generatedAt) return;
  const posts = db.spots.reduce((sum, spot) => sum + spot.posts.length, 0);
  dbHistory.unshift({ date: db.generatedAt, spots: db.spots.length, posts });
  dbHistory = dbHistory.slice(0, 10);
  try { localStorage.setItem("fp.dbHistory", JSON.stringify(dbHistory)); } catch {}
  if ($("#changes").open) showHistory();
}

function showHistory() {
  const count = (value, previous) => {
    const delta = value - previous;
    return value.toLocaleString("ru-RU") + (delta ? ` (${delta > 0 ? "+" : ""}${delta})` : "");
  };
  $("#dbHistory").replaceChildren(...dbHistory.map((row, i) => {
    const prev = dbHistory[i + 1] || row;
    const entry = document.createElement("li");
    const time = document.createElement("small");
    time.textContent = new Date(row.date).toLocaleString("ru-RU");
    entry.append(time, document.createElement("br"),
      `Точек: ${count(row.spots, prev.spots)} · Постов: ${count(row.posts, prev.posts)}`);
    return entry;
  }));
}

$("#updates").addEventListener("click", () => {
  showHistory();
  syncDetails();
  $("#changes").showModal();
});
const BTN_TEXT = { refresh: "Обновить базу", publish: "Опубликовать" };

async function runTask(url, btnId, quiet = false) {
  if (url) {
    try {
      const response = await fetch(url, { method: "POST" });
      if (!response.ok) throw new Error(response.status);
      if (quiet && !(await response.json()).started) return;
    } catch {
      toast("FishPoint не запущен");
      return;
    }
  }
  const b = $("#" + btnId);
  const busy = btnId === "publish" ? "Публикую…" : "Обновляю…";
  const tick = async () => {
    try {
      const st = await (await fetch("/api/status", { cache: "no-store" })).json();
      const lastLine = st.log.trim().split("\n").pop() || "запуск…";
      if (btnId === "refresh") {
        $("#dbStatus").textContent = st.running ? "Обновляем базу…" : !st.ok ? lastLine :
          st.result === "current" ? "База актуальна" : "База обновлена";
      }
      if (st.running) {
        b.disabled = true;
        b.textContent = busy;
        if (!quiet) toast(lastLine, 0);
        return setTimeout(tick, 1000);
      }
      b.disabled = false;
      b.textContent = BTN_TEXT[btnId];
      if (!st.ok) {
        const kept = DB ? ` Сейчас открыта ${$("#stamp").textContent}.` : "";
        return toast("Не удалось обновить базу: " + lastLine.replace(/^Ошибка: /, "") + kept, 9000);
      }
      if (st.result === "current") { if (!quiet) toast("База уже актуальная", 3000); return; }
      toast(btnId === "publish" ? lastLine : "База обновлена", 4000);
      if (btnId !== "publish") load(!quiet || !url);
    } catch {
      setTimeout(tick, 3000);
    }
  };
  tick();
}

async function initConfig() {
  try { CFG = await (await fetch("/api/config", { cache: "no-store" })).json(); } catch {}
  $("#farmtrof").hidden = !CFG.collector;
  $("#publish").hidden = !CFG.collector;
  if (CFG.collector) {
    $("#refresh").title = "Собрать свежие точки с rf4-map.ru";
    setInterval(ftStatus, 2500);
    ftStatus();
    if (S.tab === "cafe" && CAFE) renderCafe();
  }
  appStatus();
  if (CFG.remote) {
    runTask(null, "refresh", true);
    setInterval(() => {
      if (!$("#refresh").disabled && !$("#publish").disabled) {
        runTask("/api/refresh/shared", "refresh", true);
      }
    }, 15 * 60 * 1000);
  }
}

async function appStatus() {
  let st;
  try { st = await (await fetch("/api/app", { cache: "no-store" })).json(); } catch { return; }
  $("#stamp").title = "FishPoint " + st.version;
  const label = "v" + st.version + (st.state === "dev" ? " dev" : "");
  $("#appVersion").textContent = label;
  const states = { dev: "режим разработки", current: "последняя версия", checking: "проверяем обновления…",
    downloading: "скачиваем обновление…", ready: `версия ${st.latest} готова к установке`,
    error: "не удалось обновить приложение", off: "автообновление отключено" };
  $("#versionStatus").textContent = "FishPoint " + st.version + " · " + (states[st.state] || "ожидаем проверки");
  document.title = "FishPoint " + label;
  const b = $("#appUpdate");
  if (st.state === "ready") {
    b.hidden = false;
    b.textContent = `Обновить до ${st.latest}`;
    b.title = `Скачана новая версия FishPoint ${st.latest} (у вас ${st.version}). Приложение перезапустится. Если не нажимать, обновление встанет при следующем запуске.`;
    return;
  }
  if (["idle", "checking", "downloading"].includes(st.state)) setTimeout(appStatus, 3000);
}

$("#appUpdate").addEventListener("click", async () => {
  const b = $("#appUpdate");
  b.disabled = true;
  b.textContent = "Перезапуск…";
  try {
    finishEdits();
    const r = await fetch("/api/app/restart", { method: "POST" });
    if (r.ok) return window.close();
  } catch {}
  b.disabled = false;
  b.textContent = "Повторить обновление";
});

let qTimer;
$("#q").addEventListener("input", (e) => {
  clearTimeout(qTimer);
  qTimer = setTimeout(() => { S.q = e.target.value; save(); render(); }, 150);
});
$("#fishQ").addEventListener("input", (e) => {
  fishQuery = e.target.value;
  if (S.tab === "cafe") renderCafe();
  else renderFacets();
});
$("#lvl").addEventListener("input", (e) => { S.level = e.target.value; save(); render(); });
$("#sort").addEventListener("change", (e) => { S.sort = e.target.value; save(); render(); });
$("#period").addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  S.days = +b.dataset.v;
  save(); render();
});
$("#reset").addEventListener("click", () => { resetBuildFilters(); S = { ...DEFAULTS, sort: S.sort, view: S.view, tab: S.tab }; openFish = null; openBuild = null; fishQuery = ""; $("#fishQ").value = ""; save(); buildStatic(); render(); });
$("#more").addEventListener("click", () => { shown += PAGE; render(true); });
$("#refresh").addEventListener("click", () => runTask("/api/refresh", "refresh"));
$("#publish").addEventListener("click", () => runTask("/api/publish", "publish"));

let ftWasCollecting = false;
async function ftStatus() {
  try {
    const r = await (await fetch("/api/farmtrof/status", { cache: "no-store" })).json();
    $("#ftCount").textContent = r.captured ? "· " + r.captured : "";
    $("#farmtrof").title = `Открыть точки в гостевом окне. Сохранено ответов сайта: ${r.captured || 0}`;
    const b = $("#ftCollect");
    b.hidden = false;
    b.disabled = !!r.collecting || !!r.merging;
    b.textContent = r.collecting ? `Сбор: ${r.pages} стр · ${r.posts} постов…` : r.merging ? "Обновляю базу…" : "Собрать с ФармТрофа";
    if (ftWasCollecting && !r.collecting && !r.merging) {
      const res = r.result || {};
      toast(res.error || `ФармТроф: пройдено ${res.pages} стр., ${res.total} постов. База обновлена`, 7000);
      load();
    }
    ftWasCollecting = !!(r.collecting || r.merging);
  } catch {}
}
$("#ftCollect").addEventListener("click", async () => {
  const r = await fetch("/api/farmtrof/collect", { method: "POST" });
  const j = await r.json().catch(() => ({}));
  if (!r.ok || !j.ok) return toast(j.error || "Не удалось запустить сбор", 5000);
  toast("Собираю точки из публичной ленты ФармТрофа без входа", 5000);
  ftWasCollecting = true;
  ftStatus();
});
$("#farmtrof").addEventListener("click", async () => {
  try {
    const r = await fetch("/api/farmtrof/open", { method: "POST" });
    const msg = r.ok
      ? "Открываю точки ФармТрофа в гостевом окне. Для сбора нажмите «Собрать с ФармТрофа» в FishPoint"
      : r.status === 404
        ? "FishPoint обновился: закройте окно и откройте его заново с ярлыка"
        : "Не нашёл Microsoft Edge или Google Chrome";
    toast(msg, 6000);
  } catch {
    toast("Нужен запущенный FishPoint");
  }
});
initConfig();
connectGrounds();
setInterval(() => { if ($("#changes").open) syncDetails(); }, 15000);
$("#toggleFilters").addEventListener("click", () => $("#filters").showModal());
$("#allWaters").addEventListener("click", () => selectWater(null));

const toggleIn = (arr, v) => (arr.includes(v) ? arr.filter((x) => x !== v) : [...arr, v]);
$("#filters").addEventListener("click", (e) => {
  const ct = e.target.closest("[data-country]");
  if (ct) { S.countries = toggleIn(S.countries || [], ct.dataset.country); save(); render(); }
});
$("#fishList").addEventListener("change", (e) => {
  const f = e.target.dataset.fish;
  if (f) { S.fish = toggleIn(S.fish, f); save(); render(); }
});
$("#active").addEventListener("click", (e) => {
  if (e.target.closest("[data-clear-spot]")) return selectFishSpot(null);
  const c = e.target.closest("[data-rm]");
  if (!c) return;
  S[c.dataset.rm] = S[c.dataset.rm].filter((x) => x !== c.dataset.v);
  save(); render();
});

$("#grid").addEventListener("click", async (e) => {
  const water = e.target.closest("[data-water]");
  if (water) return selectWater(water.dataset.water);
  if (openClickedPost(e.target)) return;
  const calc = e.target.closest("[data-calc]");
  if (calc) {
    for (const {posts} of lastRes) {
      const post = posts.find(p => String(p.id) === calc.dataset.calc);
      if (post) return gear.open(post);
    }
    return;
  }
  const fo = e.target.closest("[data-fishopen]");
  if (fo) { rememberPage(); openFish = fo.dataset.fishopen; render(); $("main").scrollTop = 0; return; }
  const fw = e.target.closest("[data-fishwb]");
  if (fw) {
    rememberPage();
    S.wbs = [fw.dataset.fishwb]; S.view = "fish"; openFish = fw.dataset.fishname;
    save(); render(); $("main").scrollTop = 0; return;
  }
  const sh = e.target.closest("[data-sharepost]");
  if (sh) { sharePost(sh.dataset.sid, sh.dataset.sharepost); return; }
  if (e.target.closest("[data-bfmore]")) { BF.modelAll = true; render(true); return; }
  if (e.target.closest("[data-cafeopen]")) {
    const r = await fetch("/api/farmtrof/open?page=cafe", { method: "POST" }).catch(() => null);
    toast(r?.ok ? "Открываю кафе ФармТрофа. Войдите в аккаунт, если попросит" : "Не удалось открыть окно: нужен Chrome или Edge");
    return;
  }
  if (e.target.closest("[data-cafecollect]")) {
    const r = await fetch("/api/cafe/collect", { method: "POST" }).catch(() => null);
    if (!r?.ok) return toast("Откройте кафе ФармТрофа через FishPoint и дождитесь завершения других сборов.", 6000);
    loadCafe();
    return;
  }
  const bf = e.target.closest("[data-bf]");
  if (bf) {
    const k = bf.dataset.bf, v = bf.dataset.v;
    BF[k] = BF[k] === v ? "" : v;
    if (k === "rod") { BF.rig = ""; BF.model = ""; }
    try { localStorage.setItem("fp.bfilter", JSON.stringify(BF)); } catch {}
    openBuild = null; render(true); return;
  }
  const sp = e.target.closest("[data-spot]");
  if (sp) { openSpot(sp.dataset.spot); return; }
  const cp = e.target.closest("[data-copy]");
  if (cp) { copyText(cp.dataset.copy); return; }
  const f = e.target.closest("[data-fav]");
  if (f) {
    e.stopPropagation();
    toggleFav(f.dataset.fav);
    f.classList.toggle("on", favs.has(f.dataset.fav));
    return;
  }
  const moreFish = e.target.closest("[data-fishmore]");
  if (moreFish) {
    const rest = moreFish.previousElementSibling;
    rest.hidden = !rest.hidden;
    moreFish.setAttribute("aria-expanded", String(!rest.hidden));
    moreFish.textContent = rest.hidden ? `Показать все (${moreFish.dataset.fishmore})` : "Свернуть";
    return;
  }
  const c = e.target.closest(".card");
  if (c) openSpot(c.dataset.id);
});
$("#grid").addEventListener("keydown", (e) => {
  const c = e.target.closest(".card");
  if (c && e.target === c && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); openSpot(c.dataset.id); }
  const bc = e.target.closest(".build[data-buildopen]");
  if (bc && e.target === bc && !openBuild && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); showBuild(bc.dataset.buildopen); }
});

$("#drawer").addEventListener("click", async (e) => {
  if (e.target.closest("[data-close]")) return closeDrawer();
  const id = $("#drawer").dataset.id;
  if (openClickedPost(e.target)) return;
  const cp = e.target.closest("[data-copy]");
  if (cp) return copyText(cp.dataset.copy);
  if (e.target.closest("[data-share]")) return shareSpot(id);
  const sh = e.target.closest("[data-sharepost]");
  if (sh) return sharePost(sh.dataset.sid, sh.dataset.sharepost);
  if (e.target.closest("[data-fav]")) { toggleFav(id); openSpot(id); render(true); return; }
  if (e.target.closest("[data-all]")) { e.preventDefault(); drawerAll = !drawerAll; openSpot(id); return; }
  const df = e.target.closest("[data-dfish]");
  if (df) { const f = df.dataset.dfish; drawerFish = f ? toggleIn(drawerFish, f) : []; openSpot(id); return; }
});

$("#drawer").addEventListener("input", (e) => {
  if (e.target.id !== "noteTa") return;
  noteDirty = true;
  $("#noteTs").textContent = "…";
  clearTimeout(noteTimer);
  noteTimer = setTimeout(() => flushNote(), 300);
});

async function copyText(t, msg) {
  try { await navigator.clipboard.writeText(t); toast(msg || "Скопировано: " + t); }
  catch { toast(t, 8000); }
}

const photoZoom = createPhotoZoom(lightbox, delta => {
  if (currentPost?.photos.length > 1) showPhoto(currentPost.index + delta);
});

function showPhoto(index) {
  const {photos} = currentPost;
  const n = photos.length;
  if (!n) return;
  const i = currentPost.index = (index + n) % n;
  const mainPhoto = $(".photo-main img", postView);
  if (mainPhoto.getAttribute("src") !== photos[i]) mainPhoto.src = photos[i];
  for (const thumb of postView.querySelectorAll("[data-photo]")) {
    const active = +thumb.dataset.photo === i;
    thumb.setAttribute("aria-pressed", String(active));
    if (active) {
      const strip = thumb.parentElement;
      strip.scrollLeft = thumb.offsetLeft - (strip.clientWidth - thumb.offsetWidth) / 2;
    }
  }
  if (lightbox.open) {
    const image = $(".lb-img", lightbox);
    if (image.getAttribute("src") !== photos[i]) {
      photoZoom.reset();
      image.src = photos[i];
    }
    $(".lb-count", lightbox).textContent = n > 1 ? `${i + 1} / ${n}` : "";
    lightbox.querySelectorAll(".lb-nav").forEach(b => b.hidden = n < 2);
  }
}

postView.addEventListener("click", e => {
  const button = e.target.closest("button");
  if (!button) return;
  const {s, p, index} = currentPost;
  const data = button.dataset;
  if ("copy" in data) return copyText(s.coord);
  if ("sharepost" in data) return copyText(shareText(s, [p], true), "Пост скопирован для чата");
  if ("cost" in data) return gear.open(p);
  if ("rigPhoto" in data) return showRigPhoto();
  if ("photo" in data) return showPhoto(+data.photo);
  if ("step" in data) return showPhoto(index + +data.step);
  if ("zoomPhoto" in data) {
    lightbox.showModal();
    showPhoto(index);
  }
});

$("#count").addEventListener("click", (e) => {
  if (e.target.closest("[data-fishback]")) { openFish = null; render(); }
});
$("#tabs").addEventListener("click", (e) => {
  const b = e.target.closest("[data-tab]");
  if (!b || b.dataset.tab === S.tab) return;
  rememberPage();
  clearTimeout(qTimer);
  if (b.dataset.tab === "journal" || S.tab === "journal") {
    S.q = ""; $("#q").value = ""; S.wbs = [];
  }
  if (b.dataset.tab === "builds") {
    photoRigs.sync();
    S.wbs = [];
    resetBuildFilters();
  }
  S.tab = b.dataset.tab; openFish = null; openBuild = null; save(); render(); $("main").scrollTop = 0;
});
$("#viewSwitch").addEventListener("click", (e) => {
  const b = e.target.closest("[data-view]");
  if (!b) return;
  if (b.dataset.view !== S.view || openFish) rememberPage();
  S.view = b.dataset.view; openFish = null; openBuild = null; save(); render();
});

// История навигации хранится только до закрытия окна. Фильтры, заметки,
// избранное и журнал при переходе назад остаются в текущем состоянии.
const pageTrail = [];
function rememberPage() {
  pageTrail.push({tab: S.tab, view: S.view, water: S.wbs[0], fish: openFish, build: openBuild,
    spot: fishSpot?.id, query: S.q, shown, scroll: $(S.tab === "cafe" ? "#grid" : "main").scrollTop});
  if (pageTrail.length > 50) pageTrail.shift();
}

function showBuild(key) {
  rememberPage();
  openBuild = key;
  render();
  $("main").scrollTop = 0;
}

function navigateBack() {
  if (lightbox.open) {
    if (!photoZoom.reset()) lightbox.close();
    return;
  }
  // Список мест может оставаться открытым под постом, а над постом — калькулятор.
  const dialog = $("#gearCalc").open ? $("#gearCalc") : postView.open ? postView : document.querySelector("dialog[open]");
  if (dialog) {
    // Учитываем отмену закрытия редактора с несохранённой рыбалкой.
    if (dialog.dispatchEvent(new Event("cancel", {cancelable: true}))) dialog.close();
    return;
  }
  if (!$("#drawer").hidden) return closeDrawer();
  if (fishSpot) return selectFishSpot(null);
  while (pageTrail.length) {
    const prev = pageTrail.pop();
    if (prev.tab === S.tab && prev.water === S.wbs[0] && prev.view === S.view &&
        prev.fish === openFish && prev.build === openBuild && !prev.spot) continue;
    if (prev.water && DB && !DB.wbMap[prev.water]) continue;
    if (prev.tab !== S.tab && (prev.tab === "journal" || S.tab === "journal")) {
      clearTimeout(qTimer);
      S.q = prev.query;
      $("#q").value = S.q;
    }
    S.tab = prev.tab;
    S.view = prev.view;
    S.wbs = prev.water ? [prev.water] : [];
    openFish = prev.fish;
    openBuild = prev.build;
    fishSpot = findFishSpot(prev.spot);
    shown = prev.shown;
    save();
    render(true);
    $(S.tab === "cafe" ? "#grid" : "main").scrollTop = prev.scroll;
    return;
  }
  if (openFish || openBuild) { openFish = openBuild = null; render(); }
  else if (S.wbs.length) selectWater(null);
}
connectBackButton(navigateBack);

document.addEventListener("keydown", (e) => {
  if (e.defaultPrevented || e.altKey || !postView.open || $("#gearCalc").open || !currentPost.photos.length) return;
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
    e.preventDefault();
    showPhoto(currentPost.index + (e.key === "ArrowRight" ? 1 : -1));
  }
});
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || document.querySelector("dialog[open]")) return;
  if (!$("#drawer").hidden) closeDrawer();
  else if (fishSpot) selectFishSpot(null);
  else if (openFish) { openFish = null; render(); }
  else if (S.tab === "spots" && S.wbs.length) selectWater(null);
});
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.code === "KeyA" && !e.target.closest("input, textarea, [contenteditable=true]")) e.preventDefault();
  if (e.key === "/" && !document.querySelector("dialog[open]") && !["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement.tagName)) { e.preventDefault(); $("#q").focus(); }
});

const MAP = { wb: null, k: 1, tx: 0, ty: 0, drag: null, heat: localStorage.getItem("fp.heat") === "1" };

const HEAT_STOPS = [[0, [79, 179, 201]], [0.5, [233, 180, 76]], [1, [232, 76, 61]]];
function heatColor(t) {
  for (let i = 1; i < HEAT_STOPS.length; i++) {
    const [b, cb] = HEAT_STOPS[i];
    if (t <= b) {
      const [a, ca] = HEAT_STOPS[i - 1], k = (t - a) / (b - a);
      return ca.map((v, j) => Math.round(v + (cb[j] - v) * k));
    }
  }
  return HEAT_STOPS[HEAT_STOPS.length - 1][1];
}

function drawHeat(items, fish) {
  const cv = $("#heat"), wb = DB.wbMap[MAP.wb];
  $("#mapstage")?.classList.toggle("heaton", MAP.heat);
  document.querySelector("[data-heat]")?.classList.toggle("on", MAP.heat);
  if (!cv || !wb) return;
  cv.hidden = !MAP.heat;
  if (!MAP.heat) return;
  const sc = Math.min(1, 900 / wb.mapW);
  cv.width = Math.max(1, Math.round(wb.mapW * sc));
  cv.height = Math.max(1, Math.round(wb.mapH * sc));
  const ctx = cv.getContext("2d", { willReadFrequently: true });
  ctx.clearRect(0, 0, cv.width, cv.height);
  if (!items.length) return;
  const now = Date.now();
  const R = Math.max(10, Math.min(cv.width, cv.height) * 0.05);
  const ws = items.map(({ s, posts }) => {
    const use = fish ? posts.filter((p) => p.species.includes(fish)) : posts;
    return [s, hotScore(use.length ? use : s.posts, now) + 0.05 * use.length];
  });
  const max = Math.max(...ws.map(([, w]) => w), 1e-6);
  for (const [s, w] of ws) {
    const x = s.map.fx * cv.width, y = s.map.fy * cv.height;
    const g = ctx.createRadialGradient(x, y, 0, x, y, R);
    g.addColorStop(0, `rgba(0,0,0,${(0.2 + 0.8 * Math.sqrt(w / max)).toFixed(3)})`);
    g.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = g;
    ctx.fillRect(x - R, y - R, 2 * R, 2 * R);
  }
  const im = ctx.getImageData(0, 0, cv.width, cv.height), d = im.data;
  for (let i = 0; i < d.length; i += 4) {
    const a = d[i + 3];
    if (!a) continue;
    const [r, g, b] = heatColor(a / 255);
    d[i] = r; d[i + 1] = g; d[i + 2] = b; d[i + 3] = Math.min(230, a * 1.5);
  }
  ctx.putImageData(im, 0, 0);
}
const ME = JSON.parse(localStorage.getItem("fp.me") || "{}");

function parseCoord(t) {
  const m = String(t).trim().match(/^(\d{1,3})\s*[:\-,.\s]\s*(\d{1,3})$/);
  return m ? `${+m[1]}:${+m[2]}` : null;
}

function setMe(c) {
  if (c) ME[MAP.wb] = c; else delete ME[MAP.wb];
  lsSet("fp.me", JSON.stringify(ME));
  const inp = $("#mapme input");
  if (inp) inp.value = c || "";
  drawMe();
}

function drawMe() {
  const wb = DB.wbMap[MAP.wb], fit = wb?.mapFit, el = $("#memark");
  const c = ME[MAP.wb];
  if (!el) return;
  if (!fit || !c) { el.hidden = true; return; }
  const [x, y] = c.split(":").map(Number);
  el.style.left = (fit.bx + fit.kx * x) * 100 + "%";
  el.style.top = (fit.by + fit.ky * y) * 100 + "%";
  el.title = "Я здесь: " + c;
  el.hidden = false;
}

function mapCenterMe() {
  const wb = DB.wbMap[MAP.wb], fit = wb?.mapFit, c = ME[MAP.wb];
  if (!fit || !c) return toast("Введите свои координаты в поле «Я здесь» или кликните правой кнопкой по карте");
  const [x, y] = c.split(":").map(Number);
  const r = $("#mapwrap").getBoundingClientRect();
  MAP.k = Math.max(MAP.k, 1);
  MAP.tx = r.width / 2 - (fit.bx + fit.kx * x) * wb.mapW * MAP.k;
  MAP.ty = r.height / 2 - (fit.by + fit.ky * y) * wb.mapH * MAP.k;
  applyMapTransform();
}

function renderMap() {
  // только что добавленный водоём сразу открываем на карте
  const added = MAP.prevWbs ? S.wbs.filter((w) => !MAP.prevWbs.includes(w)) : [];
  MAP.prevWbs = [...S.wbs];
  if (added.length) MAP.pick = added[added.length - 1];
  if (!S.wbs.includes(MAP.pick)) MAP.pick = S.wbs[0];
  const wbSlug = MAP.pick;
  const wb = DB.wbMap[wbSlug];
  const fish = openFish;
  const eligible = lastRes.filter(r => r.s.waterbody === wbSlug && (!fish || r.posts.some(p => p.species.includes(fish))));
  const items = eligible.filter(r => validMarker(r.s));
  const unplaced = eligible.length - items.length;
  $("#more").hidden = true;

  const picker = S.wbs.length > 1
    ? S.wbs.map((w) => `<button class="chip ${w === wbSlug ? "on" : ""}" data-mappick="${w}">${esc(DB.wbMap[w]?.name || w)}</button>`).join("")
    : "";
  $("#count").innerHTML = `${esc(wb?.name || wbSlug)}: <b>${items.length}</b> ${plural(items.length, "точка", "точки", "точек")} на карте` +
    (fish ? ` · рыба <b>${esc(fish)}</b> <button class="chip on" data-fishclear>✕</button>` : "") +
    (unplaced ? ` <span class="muted">· ${unplaced} без метки</span>` : "");

  if (!wb?.mapImg) {
    $("#grid").innerHTML = `<div class="chips mappicker">${picker}</div>`;
    showEmpty("Карты нет", "Для этого водоёма в базе нет картинки карты. Обновите базу.");
    return;
  }

  if (MAP.wb !== wbSlug || !$("#mapstage")) {
    MAP.wb = wbSlug;
    $("#grid").innerHTML = `
      <div class="chips mappicker">${picker}</div>
      <div class="mapwrap" id="mapwrap">
        <div class="mapstage" id="mapstage" style="width:${wb.mapW}px;height:${wb.mapH}px">
          <img data-asset="/assets${esc(wb.mapImg)}" alt="Карта: ${esc(wb.name)}" draggable="false" width="${wb.mapW}" height="${wb.mapH}">
          <canvas id="heat" class="heat" hidden></canvas>
          <div id="markers"></div>
          <div id="memark" class="memark" hidden><span>Я</span></div>
        </div>
        <div class="mapctl">
          <button class="btn" data-zoom="1.4" aria-label="Приблизить">+</button>
          <button class="btn" data-zoom="0.714" aria-label="Отдалить">−</button>
          <button class="btn" data-zoom="fit" aria-label="Вся карта">⤢</button>
          <button class="btn" data-heat aria-label="Тепловая карта" title="Тепловая карта: где клюёт чаще и свежее">🔥</button>
          ${wb.mapFit ? `<button class="btn" data-mecenter aria-label="К моей позиции" title="К моей позиции">◎</button>` : ""}
        </div>
        ${wb.mapFit ? `<form class="mapme" id="mapme" title="Координаты с экрана игры. Или правый клик по карте">
          <label>Я здесь <input class="coord" placeholder="60:112" value="${esc(ME[wbSlug] || "")}" size="7"></label>
          <button type="button" class="btn ghost sm" data-meclear aria-label="Убрать метку">✕</button>
        </form>` : ""}
        <div class="mapcoord" id="mapcoord">${wb.mapFit ? "Наведите на карту" : ""}</div>
        ${legendHtml(!!wb.mapFit)}
        <div class="maptip" id="maptip" hidden></div>
      </div>`;
    mapFit();
    drawMe();
  } else {
    $(".mappicker").innerHTML = picker;
  }

  const now = Date.now();
  const max = Math.max(1, ...items.map((r) => r.posts.length));
  $("#markers").innerHTML = items
    .sort((a, b) => a.posts.length - b.posts.length)
    .map(({ s, posts }) => {
      const use = fish ? posts.filter((p) => p.species.includes(fish)) : posts;
      const age = now - (use[0]?._ts || 0);
      const cls = age < 3 * DAY ? "fresh" : age < 30 * DAY ? "week" : "old";
      const size = 16 + Math.round(14 * Math.sqrt(use.length / max));
      const tr = use.some((p) => p.flags.includes("трофей")) ? "tr" : "";
      const uq = use.some((p) => p.flags.includes("уникальная")) ? "uq" : "";
      return `<button class="mk ${cls} ${tr} ${uq} ${s.isArea ? "area" : ""} ${favs.has(s.id) ? "mfav" : ""}" data-spot="${esc(s.id)}"
        style="left:${s.map.fx * 100}%;top:${s.map.fy * 100}%;--sz:${size}px" aria-label="${esc(spotLabel(s))}">${use.length > 1 ? use.length : ""}</button>`;
    })
    .join("");
  MAP.last = { items, fish };
  document.querySelectorAll("[data-legflag]").forEach((b) => b.classList.toggle("on", S.flags.includes(b.dataset.legflag)));
  drawHeat(items, fish);
  applyMapTransform();
}

function legendHtml(hasFit) {
  const pref = localStorage.getItem("fp.legend");
  const open = pref ? pref === "1" : window.innerWidth > 900;
  return `<details class="maplegend" id="maplegend" ${open ? "open" : ""}>
    <summary>Обозначения</summary>
    <div class="lg-body">
      <div class="lg-h">Последний пост</div>
      <div class="lg-row"><i class="mk fresh"></i>до 3 дней</div>
      <div class="lg-row"><i class="mk week"></i>до месяца</div>
      <div class="lg-row"><i class="mk old"></i>больше месяца</div>
      <div class="lg-h">Улов</div>
      <button type="button" class="lg-row lg-btn" data-legflag="трофей"><i class="mk old tr"></i>трофей</button>
      <button type="button" class="lg-row lg-btn" data-legflag="уникальная"><i class="mk old uq"></i>уникальная</button>
      <div class="lg-h">Точка</div>
      <div class="lg-row"><i class="mk old big">5</i>размер и цифра — число постов</div>
      <div class="lg-row"><i class="mk old area"></i>известен только квадрат</div>
      <div class="lg-row"><i class="mk old mfav"></i>в избранном</div>
      ${hasFit ? `<div class="lg-row"><i class="memark lg-me"><span>Я</span></i>вы, метка «Я здесь»</div>` : ""}
      <div class="lg-tip">Колесо — масштаб · тянуть — двигать карту${hasFit ? " · клик — скопировать координаты · правый клик — «Я здесь»" : ""}</div>
    </div>
  </details>`;
}

function mapFit() {
  const wrap = $("#mapwrap"), wb = DB.wbMap[MAP.wb];
  if (!wrap || !wb) return;
  const r = wrap.getBoundingClientRect();
  MAP.k = Math.min(r.width / wb.mapW, r.height / wb.mapH);
  MAP.min = MAP.k * 0.8;
  MAP.tx = (r.width - wb.mapW * MAP.k) / 2;
  MAP.ty = (r.height - wb.mapH * MAP.k) / 2;
  applyMapTransform();
}

function applyMapTransform() {
  const st = $("#mapstage");
  if (!st) return;
  st.style.transform = `translate(${MAP.tx}px,${MAP.ty}px) scale(${MAP.k})`;
  st.style.setProperty("--ik", 1 / MAP.k);
}

function mapZoom(f, cx, cy) {
  const wrap = $("#mapwrap");
  if (!wrap) return;
  const r = wrap.getBoundingClientRect();
  if (cx == null) { cx = r.width / 2; cy = r.height / 2; }
  const k2 = Math.min(6, Math.max(MAP.min || 0.1, MAP.k * f));
  MAP.tx = cx - (cx - MAP.tx) * (k2 / MAP.k);
  MAP.ty = cy - (cy - MAP.ty) * (k2 / MAP.k);
  MAP.k = k2;
  applyMapTransform();
}

function mapGameCoord(e) {
  const wb = DB.wbMap[MAP.wb], fit = wb?.mapFit;
  if (!fit) return null;
  const r = $("#mapwrap").getBoundingClientRect();
  const fx = (e.clientX - r.left - MAP.tx) / MAP.k / wb.mapW;
  const fy = (e.clientY - r.top - MAP.ty) / MAP.k / wb.mapH;
  if (fx < 0 || fy < 0 || fx > 1 || fy > 1) return null;
  const x = Math.round((fx - fit.bx) / fit.kx), y = Math.round((fy - fit.by) / fit.ky);
  return x >= 0 && y >= 0 ? `${x}:${y}` : null;
}

function spotTip(s) {
  const r = lastRes.find((x) => x.s.id === s.id);
  const posts = r ? r.posts : s.posts;
  const fish = speciesRank(posts).slice(0, 4).map(([f]) => f).join(" · ");
  const clip = mostCommon(posts, "clip"), depth = mostCommon(posts, "depth");
  const fl = flagsOf(posts).slice(0, 4);
  return `${fl.length ? `<div class="tipflags">${fl.map(flagTag).join("")}</div>` : ""}<b>${esc(s.waterbodyName)} <span class="coord">${esc(spotLabel(s).replace(s.waterbodyName + " ", ""))}</span></b>
    <div>${esc(fish || "рыба не указана")}</div>${activityBadge(posts)}
    <div class="muted">${posts.length} ${plural(posts.length, "пост", "поста", "постов")} · ${when(posts[0]?._ts)}${clip ? ` · клипса ${esc(clip)} м` : ""}${depth ? ` · глубина ${esc(depth)}` : ""}</div>`;
}

$("#grid").addEventListener("wheel", (e) => {
  const wrap = e.target.closest("#mapwrap");
  if (!wrap || e.target.closest(".maplegend")) return;
  e.preventDefault();
  const r = wrap.getBoundingClientRect();
  mapZoom(e.deltaY < 0 ? 1.2 : 1 / 1.2, e.clientX - r.left, e.clientY - r.top);
}, { passive: false });

$("#grid").addEventListener("pointerdown", (e) => {
  const wrap = e.target.closest("#mapwrap");
  if (!wrap || e.button !== 0 || e.target.closest(".mapctl, .mk, .mapme, .maplegend")) return;
  MAP.drag = { x: e.clientX, y: e.clientY, tx: MAP.tx, ty: MAP.ty, moved: false };
  wrap.setPointerCapture(e.pointerId);
  wrap.classList.add("dragging");
});

$("#grid").addEventListener("pointermove", (e) => {
  const wrap = e.target.closest("#mapwrap");
  if (!wrap) return;
  if (MAP.drag) {
    const dx = e.clientX - MAP.drag.x, dy = e.clientY - MAP.drag.y;
    if (Math.abs(dx) + Math.abs(dy) > 4) MAP.drag.moved = true;
    MAP.tx = MAP.drag.tx + dx;
    MAP.ty = MAP.drag.ty + dy;
    applyMapTransform();
  }
  const c = mapGameCoord(e);
  const cEl = $("#mapcoord");
  if (cEl && DB.wbMap[MAP.wb]?.mapFit) cEl.innerHTML = c ? `<b class="coord">${c}</b>` : "Наведите на карту";
  const tip = $("#maptip");
  const mk = e.target.closest(".mk[data-spot]");
  if (mk && !MAP.drag) {
    const s = DB.spots.find((x) => x.id === mk.dataset.spot);
    const r = wrap.getBoundingClientRect();
    tip.innerHTML = spotTip(s);
    tip.hidden = false;
    const left = Math.min(e.clientX - r.left + 16, r.width - tip.offsetWidth - 8);
    const top = Math.min(e.clientY - r.top + 16, r.height - tip.offsetHeight - 8);
    tip.style.left = left + "px";
    tip.style.top = top + "px";
  } else if (tip) tip.hidden = true;
});

$("#grid").addEventListener("pointerup", (e) => {
  const wrap = e.target.closest("#mapwrap");
  if (!MAP.drag || !wrap) return;
  const moved = MAP.drag.moved;
  MAP.drag = null;
  wrap.classList.remove("dragging");
  if (!moved && !e.target.closest(".mk, .mapctl, .mapme, .maplegend")) {
    const c = mapGameCoord(e);
    if (c) copyText(c);
  }
});

$("#grid").addEventListener("click", (e) => {
  const z = e.target.closest("[data-zoom]");
  if (z) { z.dataset.zoom === "fit" ? mapFit() : mapZoom(parseFloat(z.dataset.zoom)); return; }
  if (e.target.closest("[data-mecenter]")) { mapCenterMe(); return; }
  if (e.target.closest("[data-heat]")) {
    MAP.heat = !MAP.heat;
    lsSet("fp.heat", MAP.heat ? "1" : "0");
    if (MAP.last) drawHeat(MAP.last.items, MAP.last.fish);
    return;
  }
  if (e.target.closest("[data-meclear]")) { setMe(null); return; }
  const lf = e.target.closest("[data-legflag]");
  if (lf) { S.flags = toggleIn(S.flags, lf.dataset.legflag); save(); render(true); return; }
  const pk = e.target.closest("[data-mappick]");
  if (pk) { MAP.pick = pk.dataset.mappick; MAP.wb = null; render(true); }
});
$("#grid").addEventListener("toggle", (e) => {
  if (e.target.id === "maplegend") try { localStorage.setItem("fp.legend", e.target.open ? "1" : "0"); } catch {}
}, true);
$("#grid").addEventListener("click", (e) => {
  if (e.target.closest("a, [data-calc], [data-post], [data-spot], [data-copy], [data-bf]")) return;
  const bo = e.target.closest("[data-buildopen]");
  if (bo) showBuild(bo.dataset.buildopen);
});
$("#count").addEventListener("click", (e) => {
  if (e.target.closest("[data-buildback]")) { openBuild = null; render(); return; }
  if (e.target.closest("[data-fishclear]")) { openFish = null; render(); }
});
$("#grid").addEventListener("submit", (e) => {
  if (e.target.id !== "mapme") return;
  e.preventDefault();
  const inp = e.target.querySelector("input");
  const c = parseCoord(inp.value);
  if (!inp.value.trim()) return setMe(null);
  if (!c) return toast("Формат координат: 60:112");
  setMe(c);
  mapCenterMe();
  inp.blur();
});
$("#grid").addEventListener("contextmenu", (e) => {
  if (!e.target.closest("#mapwrap") || e.target.closest(".mapctl, .mapme, .maplegend")) return;
  const c = mapGameCoord(e);
  if (!c) return;
  e.preventDefault();
  setMe(c);
  toast("Я здесь: " + c);
});
window.addEventListener("resize", () => { if (MAP.wb) mapFit(); });

const appearance = $("#appearance");
const themeForm = $("form", appearance);
const defaultTheme = { cards: "inventory", scene: "game", panels: "classic" };
function displayTheme(options) {
  const theme = {};
  for (const [key, fallback] of Object.entries(defaultTheme)) {
    const choices = themeForm.elements.namedItem(key);
    const value = [...choices].some(input => input.value === options?.[key]) ? options[key] : fallback;
    choices.value = value;
    document.documentElement.dataset[key] = value;
    theme[key] = value;
  }
  updateLandscape(Date.now() + clockOffset);
  return theme;
}
for (const pane of [$("main"), $("#filters")]) {
  pane.addEventListener("scroll", () => {
    pane.classList.toggle("scrolled", pane.scrollTop > 2);
  }, { passive: true });
}
let savedTheme = displayTheme(defaultTheme);
$("#themeButton").addEventListener("click", () => appearance.showModal());
themeForm.addEventListener("change", () => displayTheme(Object.fromEntries(new FormData(themeForm))));
$("#classicTheme").addEventListener("click", () => displayTheme({ cards: "classic", scene: "classic", panels: "classic" }));
themeForm.addEventListener("submit", e => {
  if (e.submitter?.value !== "save") return;
  savedTheme = displayTheme(Object.fromEntries(new FormData(themeForm)));
  pushUser();
});
appearance.addEventListener("close", () => displayTheme(savedTheme));

function userSnapshot() {
  return { v: 1, savedAt: new Date().toISOString(), favs: [...favs], notes, journal: journal.snapshot(), me: ME, filters: S, heat: !!MAP.heat, theme: savedTheme };
}

const writeWindow = crypto.randomUUID();
let writeSeq = 0;
async function pushUser(leaving = false) {
  if (!userReady) { toast("Личные данные ещё не загружены. Запись недоступна.", 5000); return false; }
  clearTimeout(userTimer);
  userTimer = null;
  try {
    let path = "/api/user";
    let body = JSON.stringify(userSnapshot());
    // keepalive ограничен 64 КиБ на все незавершённые запросы.
    if (leaving && pendingNote && new Blob([body]).size > 28000) {
      path += "/note";
      body = JSON.stringify(pendingNote);
    }
    const headers = { "Content-Type": "application/json", "X-FishPoint-Window": writeWindow,
      "X-FishPoint-Write": String(++writeSeq) };
    const r = await fetch(path, { method: "POST", headers, body,
      keepalive: leaving && new Blob([body]).size < 64000 });
    if (!r.ok) throw new Error(r.status);
    return true;
  } catch {
    toast("Не удалось сохранить настройки и личные данные в файл", 5000);
    return false;
  }
}

function applyUser(u) {
  journal.restore(u.journal);
  savedTheme = displayTheme(u.theme);
  favs = new Set(Array.isArray(u.favs) ? u.favs : []);
  notes = u.notes && typeof u.notes === "object" ? u.notes : {};
  S = restoreFilters(u.filters);
  if (![0, 1, 3, 7, 14].includes(S.days)) S.days = 14;
  if (S.view === "builds") { S.tab = "builds"; S.view = "fish"; }
  if (!["spots", "builds", "cafe", "journal"].includes(S.tab)) S.tab = "spots";
  for (const k of Object.keys(ME)) delete ME[k];
  Object.assign(ME, u.me || {});
  MAP.heat = !!u.heat;
  noteNormCache.clear();
}

async function pullUser() {
  let u = null;
  try {
    const r = await fetch("/api/user", { cache: "no-store" });
    if (r.ok) u = await r.json();
  } catch {}
  if (!u || u.readError) {
    toast("Не удалось прочитать личные данные. Сохранение отключено до перезапуска, чтобы не потерять записи.", 10000);
    return;
  }
  if (u.v) applyUser(u);
  // При запуске показываем список водоёмов. Прямую ссылку на водоём обработает load().
  if (S.tab === "spots") S.wbs = [];
  userReady = true;
  $("#themeButton").disabled = false;
  // файла ещё нет: переносим то, что было в браузере
  if (u && u.empty && (favs.size || Object.keys(notes).length || Object.keys(ME).length)) pushUser();
}

function mergeUser(inc) {
  let nNotes = 0, nFavs = 0;
  for (const id of Array.isArray(inc.favs) ? inc.favs : []) if (!favs.has(id)) { favs.add(id); nFavs++; }
  for (const [id, n] of Object.entries(inc.notes || {})) {
    if (!n?.t) continue;
    if (!notes[id] || (n.ts || 0) > (notes[id].ts || 0)) { notes[id] = { t: String(n.t), ts: n.ts || Date.now() }; nNotes++; }
  }
  for (const [wb, c] of Object.entries(inc.me || {})) if (!ME[wb] && parseCoord(c)) ME[wb] = parseCoord(c);
  noteNormCache.clear();
  return [nFavs, nNotes, journal.merge(inc.journal)];
}

$("#exportUser").addEventListener("click", async () => {
  if (!await pushUser()) return;
  location.href = "/api/user/export";
  toast("Файл сохранён в папку «Загрузки»", 4000);
});
$("#importUser").addEventListener("click", () => $("#importFile").click());
$("#importFile").addEventListener("change", async (e) => {
  const f = e.target.files[0];
  e.target.value = "";
  if (!f) return;
  let inc;
  try { inc = JSON.parse(await f.text()); } catch { return toast("Это не файл FishPoint", 4000); }
  if (!inc || typeof inc !== "object" || (!Array.isArray(inc.favs) && !inc.notes && !Array.isArray(inc.journal)))
    return toast("В файле нет данных FishPoint", 4000);
  const old = JSON.parse(JSON.stringify(userSnapshot()));
  const [nf, nn, nj] = mergeUser(inc);
  if (!await pushUser()) { applyUser(old); return; }
  render(true);
  toast(`Добавлено: ${nf} в избранное, ${nn} ${plural(nn, "заметка", "заметки", "заметок")}, ${nj} ${plural(nj, "рыбалка", "рыбалки", "рыбалок")}`, 5000);
});

Promise.all([pullUser(), gear.load(), loadRigs(), photoRigs.sync(), loadGuides(), loadFishImages(), loadIngredients()]).finally(() => {
  buildStatic();
  load();
});
