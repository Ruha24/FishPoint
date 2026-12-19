"use strict";

// Рыбалка относится к водоёму. Координаты хранятся только в строке конкретного трофея.
const journal = (() => {
  const trips = new Map();
  const bites = ["Не отмечен", "Не клевало", "Слабый", "Средний", "Хороший", "Отличный"];
  const fmt = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 2 });
  const displayDate = date => date.split("-").reverse().join(".");
  const duration = m => [m >= 60 && Math.floor(m / 60) + " ч", m % 60 && m % 60 + " мин"].filter(Boolean).join(" ");
  const numbered = (n, ...forms) => fmt.format(n) + " " + plural(n, ...forms);
  const silver = amount => amount == null ? "—" : fmt.format(amount);
  const positive = n => Number.isSafeInteger(n) && n > 0;
  const text = (value, limit) => typeof value === "string" ? value.trim().slice(0, limit) : "";
  let busy = false;

  function readTrip(input) {
    if (!input || !/^[\w-]{1,80}$/.test(text(input.id, 81)) || !positive(input.ts) ||
        !/^[a-z0-9_-]{1,80}$/.test(text(input.water, 81)) || !positive(input.minutes) ||
        !/^\d{4}-\d{2}-\d{2}$/.test(input.date) || !Array.isArray(input.catches)) return null;
    const date = new Date(input.date + "T00:00:00Z");
    if (!Number.isFinite(date.getTime()) || date.toISOString().slice(0, 10) !== input.date) return null;
    const catches = [];
    for (const row of input.catches) {
      const fish = text(row?.fish, 100);
      if (!fish || !positive(row.count)) return null;
      const item = { fish, count: row.count, bait: text(row.bait, 120) };
      if (row.trophy === true) {
        if (row.weight != null && (!Number.isFinite(row.weight) || row.weight <= 0)) return null;
        const coord = row.coord ? parseCoord(text(row.coord, 16)) : "";
        if (row.coord && !coord) return null;
        Object.assign(item, { trophy: true, count: 1, coord, weight: row.weight ?? null });
      }
      catches.push(item);
    }
    return {
      id: input.id.trim(), ts: input.ts, water: input.water.trim(), date: input.date,
      minutes: input.minutes, silver: Number.isFinite(input.silver) ? input.silver : null,
      bite: bites.includes(input.bite) ? input.bite : bites[0], note: text(input.note, 2000), catches,
    };
  }

  function merge(rows) {
    let added = 0;
    if (!Array.isArray(rows)) return added;
    for (const raw of rows) {
      const trip = readTrip(raw);
      if (!trip) continue;
      const old = trips.get(trip.id);
      if (!old) added++;
      if (!old || trip.ts > old.ts) trips.set(trip.id, trip);
    }
    return added;
  }

  function totals(rows) {
    let count = 0, trophies = 0, minutes = 0, paidMinutes = 0, cents = 0;
    for (const trip of rows) {
      for (const fish of trip.catches) {
        count += fish.count;
        if (fish.trophy) trophies++;
      }
      minutes += trip.minutes;
      // Пустой доход означает, что игрок его не записал. Ноль учитывается.
      if (trip.silver != null) {
        paidMinutes += trip.minutes;
        cents += Math.round(trip.silver * 100);
      }
    }
    return { count, trophies, minutes, silver: paidMinutes ? cents / 100 : null,
      rate: paidMinutes ? cents * 60 / 100 / paidMinutes : null };
  }

  function summary(rows) {
    if (!rows.length) return "";
    const t = totals(rows);
    const stats = [["Рыбалки", rows.length], ["На воде", duration(t.minutes)], ["Улов, шт.", t.count],
      ["Трофеи", t.trophies], ["Серебро", silver(t.silver)], ["Серебро в час", silver(t.rate)]];
    return `<dl class="j-stats" title="В среднем за час учитываются только рыбалки с указанным доходом">
      ${stats.map(([label, value]) => `<div><dt>${label}</dt><dd>${value}</dd></div>`).join("")}</dl>`;
  }

  function waterCard(w, rows) {
    const t = totals(rows);
    return `<button class="water-card" data-water="${esc(w.slug)}">
      <img class="water-cover" src="waterbodies/${encodeURIComponent(w.slug)}.webp" alt="">
      ${rows.length ? `<span class="water-level">${numbered(rows.length, "рыбалка", "рыбалки", "рыбалок")}</span>` : ""}
      <strong>${esc(w.name)}</strong>
      ${rows.length ? `<span class="water-spots">${t.count} шт. · ${numbered(t.trophies, "трофей", "трофея", "трофеев")}</span>` : ""}
    </button>`;
  }

  function catchLine(item) {
    const { fish, count, trophy, coord, weight, bait } = item;
    return `<li class="${trophy ? "j-trophy" : ""}">
      ${trophy ? '<span class="j-gold">★ Трофей</span>' : ""}
      <strong>${esc(fish)}</strong>
      ${trophy ? (weight ? `<b>${weight.toLocaleString("ru-RU")} кг</b>` : "") : `× ${count}`}
      ${bait ? `<span class="muted">${esc(bait)}</span>` : ""}
      ${coord ? `<button class="btn coord" title="Скопировать точку трофея" data-copy="${esc(coord)}">${esc(coord)}</button>` : ""}
    </li>`;
  }

  function entryCard(trip) {
    const t = totals([trip]);
    return `<article class="j-entry">
      <header><time datetime="${trip.date}">${displayDate(trip.date)}</time>
        <span>${duration(t.minutes)}</span>
        ${trip.bite !== bites[0] ? `<span class="j-bite">${trip.bite === "Не клевало" ? trip.bite : trip.bite + " клёв"}</span>` : ""}
      </header>
      <div class="j-earnings"><b>${t.count ? `Улов · ${t.count} шт.` : "Без улова"}</b>
        ${t.silver == null ? "" : `<span>${silver(t.silver)} серебра · ${silver(t.rate)} в час</span>`}
      </div>
      ${trip.catches.length ? `<ul>${trip.catches.map(catchLine).join("")}</ul>` : ""}
      ${trip.note ? `<p>${esc(trip.note)}</p>` : ""}
      <footer>
        <button class="linkbtn" data-j-edit="${trip.id}">Изменить</button>
        <button class="linkbtn" data-j-delete="${trip.id}">Удалить</button>
      </footer>
    </article>`;
  }

  function waters() {
    const list = new Map((DB?.waterbodies || []).map(w => [w.slug, w]));
    // Сохранённые записи доступны, даже если база точек временно не загрузилась.
    for (const t of trips.values()) if (!list.has(t.water)) list.set(t.water, { slug: t.water, name: t.water });
    return list;
  }

  function show() {
    const list = waters();
    const selected = list.get(S.wbs[0]);
    const query = norm(S.q).trim().split(/\s+/).filter(Boolean);
    const matches = text => query.every(term => norm(text).includes(term));
    const rows = [...trips.values()].filter(t => {
      if (selected && selected.slug !== t.water) return false;
      return !query.length || matches([list.get(t.water).name, t.date, displayDate(t.date), t.bite, t.note,
        ...t.catches.flatMap(f => [f.fish, f.coord, f.bait, f.trophy && "трофей"])].join(" "));
    }).sort((a, b) => b.date.localeCompare(a.date) || b.ts - a.ts);
    const byWater = new Map();
    for (const row of rows) {
      if (!byWater.has(row.water)) byWater.set(row.water, []);
      byWater.get(row.water).push(row);
    }
    const choices = [...list.values()].filter(w => byWater.has(w.slug) || matches(w.name));
    choices.sort((a, b) => Number(byWater.has(b.slug)) - Number(byWater.has(a.slug)));
    $("#count").textContent = selected ? selected.name : "Журнал рыбалок";
    const body = selected
      ? rows.map(entryCard).join("")
      : choices.map(w => waterCard(w, byWater.get(w.slug) || [])).join("");
    const empty = query.length ? "Записей по запросу нет. Измените поиск."
      : selected ? "На этом водоёме пока нет записей." : "Для выбора водоёма нужна база точек.";
    $("#grid").innerHTML = `
      <div class="j-tools">
        <button class="btn primary" data-j-new ${list.size ? "" : "disabled"}>+ Записать рыбалку</button>
        ${!trips.size ? '<span class="muted">Улов и доход за рыбалку, вес и точка каждого трофея</span>' : ""}
        <div><button class="linkbtn" data-j-export title="Сохранить журнал и остальные личные данные">Экспорт данных</button>
          <button class="linkbtn" data-j-import title="Загрузить личные данные из файла FishPoint">Импорт данных</button></div>
      </div>
      ${summary(rows)}
      ${body ? `<div class="${selected ? "j-entries" : "j-waters"}">${body}</div>` : `<div class="j-empty">${empty}</div>`}`;
  }

  function catchForm(row) {
    const kind = row.trophy ? "Трофей" : "Рыба";
    return `<div class="j-row${row.trophy ? " j-trophy" : ""}">
      <label>${row.trophy ? "★ Трофей" : kind}
        <input name="fish" list="jFish" value="${esc(row.fish)}" maxlength="100" required placeholder="Вид рыбы">
      </label>
      ${row.trophy ? `
        <label>Вес, кг<input name="weight" value="${esc(row.weight)}" inputmode="decimal" placeholder="4,250" maxlength="10"></label>
        <label>Точка<input name="coord" value="${esc(row.coord)}" placeholder="60:112" maxlength="12"></label>`
        : `<label>Кол-во, шт.<input name="count" type="number" min="1" step="1" value="${row.count || 1}" required></label>`}
      <label>Наживка<input name="bait" maxlength="120" value="${esc(row.bait)}" placeholder="Например, червь"></label>
      <button class="btn ghost" type="button" data-j-remove aria-label="Убрать строку" title="Убрать строку">×</button>
    </div>`;
  }

  // В русском и английском языках системный разделитель дробной части может отличаться.
  function decimal(field, weight = false) {
    const value = field.value.trim().replace(/\s/g, "").replace(",", ".");
    if (!value) return null;
    const ok = weight ? /^\d+(\.\d{1,3})?$/.test(value) && Number(value) > 0 : /^-?\d+(\.\d{1,2})?$/.test(value);
    if (!ok) invalid(field, weight ? "Введите вес в килограммах, например 4,250" : "Введите доход в серебре, например 120,50");
    return Number(value);
  }

  function invalid(field, msg) {
    field.setCustomValidity(msg);
    field.reportValidity();
    throw new Error(msg);
  }

  function readCatch(row) {
    const fish = $("[name=fish]", row);
    if (!fish.value.trim()) invalid(fish, "Укажите вид рыбы");
    const item = { fish: fish.value.trim(), bait: $("[name=bait]", row).value.trim(), count: 1 };
    const coord = $("[name=coord]", row);
    if (!coord) item.count = Number($("[name=count]", row).value);
    else {
      item.trophy = true;
      item.weight = decimal($("[name=weight]", row), true);
      item.coord = coord.value.trim() ? parseCoord(coord.value) : "";
      if (coord.value.trim() && !item.coord) invalid(coord, "Введите координаты трофея, например 60:112");
    }
    return item;
  }

  async function commit(old, trip) {
    busy = true;
    const id = trip?.id || old.id;
    if (trip) trips.set(id, trip);
    else trips.delete(id);
    let ok = false;
    try {
      ok = await pushUser();
      return ok;
    } finally {
      if (!ok) {
        if (old) trips.set(id, old);
        else trips.delete(id);
      }
      busy = false;
    }
  }

  function edit(old) {
    const list = waters();
    const selected = old?.water || S.wbs[0];
    const species = new Set();
    for (const spot of DB?.spots || []) for (const p of spot.posts) for (const name of p.species) species.add(name);
    for (const t of trips.values()) for (const row of t.catches) species.add(row.fish);
    const now = new Date();
    const today = new Date(now.getTime() - now.getTimezoneOffset() * 60000).toISOString().slice(0, 10);
    const dialog = document.createElement("dialog");
    dialog.id = "jEditor";
    dialog.setAttribute("aria-labelledby", "jTitle");
    dialog.innerHTML = `
      <form autocomplete="off">
        <h2 id="jTitle">${old ? "Изменить запись" : "Новая рыбалка"}</h2>
        <div class="j-fields">
          <label>Водоём<select name="water" required>
            <option value="">Выберите водоём</option>
            ${[...list.values()].map(w => `<option value="${esc(w.slug)}" ${w.slug === selected ? "selected" : ""}>${esc(w.name)}</option>`).join("")}
          </select></label>
          <label>Дата<input name="date" type="date" required max="${today}" value="${old?.date || today}"></label>
          <label>Клёв<select name="bite">${bites.map(b => `<option ${old?.bite === b ? "selected" : ""}>${b}</option>`).join("")}</select></label>
          <label>Время, мин<input name="minutes" type="number" min="1" step="1" required value="${old?.minutes ?? 60}"></label>
          <label>Доход, серебро<input name="silver" inputmode="decimal" maxlength="14" placeholder="Не указан" value="${esc(old?.silver?.toString().replace(".", ","))}"></label>
          <output id="jRate"></output>
        </div>
        <div class="j-section">
          <h3>Улов</h3>
          <button type="button" class="btn" data-j-add>+ Рыба</button>
          <button type="button" class="btn j-gold" data-j-add-trophy>+ Трофей</button>
        </div>
        <p class="hint">Добавляйте каждый трофей отдельно, он автоматически входит в общий улов. Вес и точку можно пропустить.</p>
        <datalist id="jFish">${[...species].sort((a, b) => a.localeCompare(b, "ru")).map(f => `<option value="${esc(f)}"></option>`).join("")}</datalist>
        <div id="jRows">${old?.catches.map(catchForm).join("") || ""}</div>
        <label>Заметка<textarea name="note" rows="2" maxlength="2000" placeholder="Что сработало на водоёме">${esc(old?.note)}</textarea></label>
        <footer>
          <span role="alert"></span>
          <button class="btn ghost" type="button" data-j-cancel>Отмена</button>
          <button class="btn primary" type="submit">Сохранить</button>
        </footer>
      </form>`;
    document.body.append(dialog);
    const form = $("form", dialog), fields = form.elements, rows = $("#jRows", dialog);
    const error = $("[role=alert]", form);
    const report = () => {
      const value = fields.silver.value.trim().replace(/\s/g, "").replace(",", ".");
      const rate = value && fields.minutes.valueAsNumber > 0 ? Number(value) * 60 / fields.minutes.valueAsNumber : null;
      $("#jRate", form).textContent = Number.isFinite(rate) ? silver(rate) + " серебра в час" : "";
    };
    report();
    let dirty = false;
    form.oninput = e => { dirty = true; error.textContent = ""; e.target.setCustomValidity(""); report(); };
    dialog.onclose = () => dialog.remove();
    dialog.oncancel = e => {
      if (busy || (dirty && !confirm("Закрыть без сохранения изменений?"))) e.preventDefault();
    };
    form.onclick = e => {
      if (busy) return;
      const btn = e.target.closest("button");
      if (!btn) return;
      if (btn.matches("[data-j-cancel]")) {
        if (!dirty || confirm("Закрыть без сохранения изменений?")) dialog.close();
      } else if (btn.matches("[data-j-remove]")) {
        btn.closest(".j-row").remove();
        dirty = true;
      } else if (btn.matches("[data-j-add],[data-j-add-trophy]")) {
        rows.insertAdjacentHTML("beforeend", catchForm({ trophy: btn.matches("[data-j-add-trophy]") }));
        $("input", rows.lastElementChild).focus();
        dirty = true;
      }
    };
    form.onsubmit = async e => {
      e.preventDefault();
      if (busy) return;
      const trip = { id: old?.id || crypto.randomUUID(), ts: Date.now(), water: fields.water.value,
        date: fields.date.value, minutes: fields.minutes.valueAsNumber, bite: fields.bite.value, note: fields.note.value.trim() };
      try {
        trip.silver = decimal(fields.silver);
        trip.catches = [...rows.children].map(readCatch);
      } catch (e) { error.textContent = e.message; return; }
      if (!readTrip(trip)) { error.textContent = "Проверьте значения полей"; return; }
      form.inert = true;
      if (!await commit(old, trip)) {
        form.inert = false;
        error.textContent = "Не удалось записать данные. Попробуйте ещё раз.";
        return;
      }
      dialog.close();
      S.q = "";
      $("#q").value = "";
      selectWater(trip.water);
      toast("Рыбалка сохранена");
    };
    dialog.showModal();
  }

  document.getElementById("grid").addEventListener("click", async e => {
    if (S.tab !== "journal" || busy) return;
    const btn = e.target.closest("button");
    if (!btn) return;
    if (btn.matches("[data-j-new]")) return edit();
    if (btn.matches("[data-j-export]")) return $("#exportUser").click();
    if (btn.matches("[data-j-import]")) return $("#importUser").click();
    const trip = trips.get(btn.dataset.jEdit || btn.dataset.jDelete);
    if (!trip) return;
    if (btn.dataset.jEdit) return edit(trip);
    if (!confirm(`Удалить рыбалку за ${displayDate(trip.date)} вместе с уловом и трофеями?`)) return;
    if (await commit(trip, null)) {
      if (S.tab === "journal") show();
      toast("Запись удалена");
    }
  });

  return {
    render: show,
    snapshot: () => [...trips.values()],
    restore(rows) { trips.clear(); merge(rows); },
    merge,
  };
})();
