"use strict";

// Актуальность — сигнал активности в постах. Не предсказывает вероятность поклёвки.
function activity(posts, now = Date.now()) {
  let latest = 0;
  const authors = new Set(), days = new Set(), recent = new Set();
  for (const p of posts) {
    if (!p._ts || p._ts > now + 5 * 60000) continue;
    latest = Math.max(latest, p._ts);
    if (now - p._ts > 7 * DAY) continue;
    const name = norm(p.values?.author?.text).trim().replace(/^@/, "");
    if (name && !/^(?:аноним|не указан|неизвестно|unknown|[-—])$/.test(name)) authors.add(name);
    recent.add(p.id);
    days.add(Math.floor((p._ts + 3 * 3600000) / DAY));
  }
  const age = Math.max(0, now - latest) / DAY;
  const score = latest ? Math.round(60 * 2 ** (-age / 3)
    + 20 * Math.min(1, Math.max(0, authors.size - 1) / 3)
    + 10 * Math.min(1, Math.max(0, days.size - 1) / 2)
    + 10 * Math.min(1, Math.max(0, recent.size - 1) / 5)) : 0;
  return { score, latest, recent: recent.size, authors: authors.size, days: days.size };
}

function activityBadge(posts, a = activity(posts)) {
  const title = `За 7 дней · постов ${a.recent} · известных авторов ${a.authors} · дней с постами ${a.days}. До 60 баллов за свежесть, 20 за разных авторов, 20 за повторные публикации. Это активность в постах, а не вероятность клёва.`;
  return `<span class="spot-rating" data-band="${a.score >= 50 ? 'high' : a.score >= 20 ? 'medium' : 'low'}" title="${esc(title)}">Актуальность <b>${a.score} / 100</b></span>`;
}

function unitPrice(order) {
  const count = String(order.details).match(/^\s*(\d+)\s*(?:шт\.?)?\s*(?:·|$)/i);
  const total = cafeSilver(order.price);
  return count && +count[1] > 0 && Number.isFinite(total) ? total / +count[1] : null;
}

function validMarker(s) {
  return !!s.map && [s.map.fx, s.map.fy].every(x => Number.isFinite(x) && x >= 0 && x <= 1);
}

function fishingIndex(db) {
  const index = new Map();
  for (const s of db.spots) {
    s.outsideMap = !!s.map && !validMarker(s);
    if (!s.coord || s.outsideMap) continue;
    const species = new Map();
    for (const p of s.posts) for (const fish of p.species) {
      const key = fishKey(fish);
      if (!species.has(key)) species.set(key, []);
      species.get(key).push(p);
    }
    for (const [key, posts] of species) {
      if (!index.has(key)) index.set(key, []);
      index.get(key).push({s, posts, latest: posts[0]._ts || 0});
    }
  }
  return index;
}

function orderGrounds(wb, fish, now) {
  if (!wb || !DB) return { count: 0, latest: 0, fresh: 0 };
  const rows = DB.grounds.get(fishKey(fish)) || [];
  const local = rows.filter(r => r.s.waterbody === wb.slug);
  return {
    count: local.length,
    latest: local.reduce((v, r) => Math.max(v, r.latest), 0),
    fresh: local.filter(r => r.latest >= now - 7 * DAY).length,
  };
}

function sortOrders(orders, wb, now) {
  if (S.cafeSort === "price") return orders.sort((a,b) => cafeSilver(a.price) - cafeSilver(b.price));
  const data = new Map(orders.map(o => [o, { unit: unitPrice(o), ...orderGrounds(wb, o.fish, now) }]));
  return orders.sort((a, b) => {
    const x = data.get(a), y = data.get(b);
    const price = cafeSilver(a.price) - cafeSilver(b.price);
    const expired = Number(a.expires <= now) - Number(b.expires <= now);
    if (expired) return expired;
    if (S.cafeSort === "unit") return (y.unit ?? -1) - (x.unit ?? -1) || price;
    if (S.cafeSort === "time") return a.expires - b.expires || price;
    if (S.cafeSort === "fresh") return y.fresh - x.fresh || y.latest - x.latest || price;
    return price;
  });
}

function orderActions(order, wb, expired, now) {
  const unit = unitPrice(order);
  const cost = unit === null ? "" : `<span class="per-fish">${unit.toLocaleString("ru-RU", {minimumFractionDigits:2,maximumFractionDigits:2})} / шт.</span>`;
  return expired ? cost : cost + groundsButton(wb, order.fish, now);
}

function groundsButton(wb, fish, now) {
  if (!wb) return "";
  const { fresh, count } = orderGrounds(wb, fish, now);
  const hint = `На этом водоёме точек с координатами — ${count}, из них с постами за неделю — ${fresh}`;
  const label = S.tab === "spots"
    ? `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <path d="M2 12h5l3-9 4 18 3-9h5"/>
      </svg>Актуальность точек <span>${fresh} за неделю</span>`
    : `Где ловить${fresh ? ` <span>· ${fresh}</span>` : ""}`;
  return `<button type="button" class="find-ground" data-grounds="${esc(fish)}" data-lake="${esc(wb.slug)}"
    aria-haspopup="dialog" aria-controls="grounds" title="${esc(hint)}">${label}</button>`;
}

function groundRow({s, posts, rating}) {
  // Условия всегда из одного поста. Не смешиваем разные способы ловли.
  const p = posts[0];
  const get = k => p.values[k]?.text?.trim();
  const clip = get("clip");
  const bait = get("bait") || get("lureset");
  const mix = ["gbase", "gadd", "gflavor"].map(get).filter(Boolean).join(" · ");
  const info = [["Клипса", clip && (/^\d+(?:[.,–-]\d+)?$/.test(clip) ? clip + " м" : clip)],
                ["Наживка", bait], ["Дип", get("dip")], ["Прикормка", mix]].filter(([,v])=>v);
  const filter = S.tab === "spots";
  const coord = esc(s.coord);
  const location = filter
    ? `<span class="ground-place"><span class="coord">${coord}</span>
        <button type="button" data-copy="${coord}" title="Копировать координаты" aria-label="Копировать ${coord}">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <rect x="8" y="8" width="13" height="13" rx="2"/><path d="M5 16a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2"/>
          </svg>
        </button></span>`
    : `<button class="btn ghost coord" title="Копировать координаты" data-copy="${coord}">${coord} ⧉</button>`;
  return `<article class="ground-row"${filter ? ` data-ground-id="${esc(s.id)}"` : ""}>
    <div><b>${esc(s.waterbodyName)}</b>
      ${location}
      ${activityBadge(posts, rating)}</div>
    ${info.length ? `<dl>${info.map(([k,v])=>`<dt>${k}</dt><dd>${esc(v)}</dd>`).join("")}</dl>`
        : '<p class="muted">Условия в посте не указаны</p>'}
    <footer><span>${p._ts ? postDate.format(p._ts) + " МСК" : "Дата неизвестна"}</span>
      <button class="linkbtn" data-sid="${esc(s.id)}" data-post="${esc(p.id)}">${filter ? "Последний пост" : "Открыть пост →"}</button>
      ${filter ? `<button type="button" class="linkbtn ground-filter" aria-label="Посты точки ${esc(s.waterbodyName)} ${coord}">Посты точки →</button>` : ""}</footer>
  </article>`;
}

function showGrounds(water, fish) {
  const modal = $("#grounds");
  const now = Date.now() + clockOffset;
  const rows = (DB?.grounds.get(fishKey(fish)) || []).map(r=>({...r, rating:activity(r.posts, now)}))
    .sort((a,b)=>b.rating.score-a.rating.score || b.latest-a.latest);
  const local = rows.filter(r=>r.s.waterbody===water);
  const others = rows.filter(r=>r.s.waterbody!==water);
  const cafe = S.tab === "cafe";
  $("#groundsTitle").textContent = (cafe ? "Где ловить" : "Актуальность точек") + " · " + (DB?.fishName(fish) || fish);
  const hint = cafe ? "Вес улова сверьте с заказом."
    : "Нажмите на точку, чтобы оставить в ленте только её посты.";
  $("#groundsList").innerHTML = `<h3>${esc(DB?.wbMap[water]?.name)} · ${local.length}</h3>
    <p class="hint">Показаны точки за всё время. Условия взяты из последнего поста по этой рыбе. ${hint}</p>
    ${local.length ? local.map(groundRow).join("") : '<p>Здесь пока нет точек с подходящими координатами для этой рыбы.</p>'}
    ${others.length ? `<details ${local.length ? "" : "open"}><summary>Другие водоёмы · ${others.length}</summary>${others.map(groundRow).join("")}</details>` : ""}`;
  modal.showModal();
  modal.scrollTop = 0;
}

function connectGrounds() {
  $("#grid").addEventListener("click", e => {
    const b = e.target.closest("[data-grounds]");
    if (b) showGrounds(b.dataset.lake, b.dataset.grounds);
  });
  $("#groundsList").addEventListener("click", e => {
    const b = e.target.closest("[data-copy]");
    if (b) return copyText(b.dataset.copy);
    if (openClickedPost(e.target)) return;
    const row = e.target.closest("[data-ground-id]");
    if (row) selectFishSpot(row.dataset.groundId);
  });
  $("#cafeSort").addEventListener("change", e => {
    S.cafeSort = e.target.value;
    save(); renderCafe(); $("#grid").scrollTop = 0;
  });
}

async function syncDetails() {
  const read = async name => {
    try {
      const r = await fetch("/api/" + name, { cache: "no-store" });
      if (r.ok) return await r.json();
    } catch {}
    return {};
  };
  const [st, cafe, assets] = await Promise.all(["status","cafe","assets"].map(read));
  const stamp = t => t ? postDate.format(t) : "Нет данных";
  const next = cafe.sharedAt && cafe.refreshAt
    ? cafe.refreshAt > Date.now() ? (cafe.nextEstimate ? "≈ " : "Не раньше ") + stamp(cafe.refreshAt + clockOffset)
                                  : "Ожидаем публикацию"
    : "Нет данных";
  const rows = [
    ["Сбор заказов",stamp(cafe.sharedAt)],
    ["Следующий сбор", next],
    ["Проверка базы", stamp(st.checkedAt)],
    ["База точек",stamp(DB?.generatedAt && Date.parse(DB.generatedAt))],
    ["Новых постов при загрузке",st.newPosts == null ? "Нет сравнения" : st.newPosts.toLocaleString("ru-RU")],
  ];
  if (st.updatedAt) rows.push(["Последняя загрузка", stamp(st.updatedAt)]);
  if (cafe.syncError) rows.push(["Кафе", "Нет связи с общей базой"]);
  if (assets.totalMaps) {
    rows.push(["Карты офлайн", `${assets.maps} из ${assets.totalMaps}`],
      ["Значки в кэше", `${assets.fish} рыб · ${assets.gear} снастей и компонентов`]);
  }
  $("#syncInfo").innerHTML = rows.map(([k,v]) => `<dt>${esc(k)}</dt><dd>${esc(v)}</dd>`).join("");
}
