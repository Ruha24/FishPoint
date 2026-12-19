"use strict";

const gear = (() => {
  const slots = [
    ["rod", "Удилище"], ["reel", "Катушка"], ["line", "Леска"],
    ["leader", "Поводок"], ["leadcore", "Лидкор"], ["hook", "Крючок"]
  ];
  const catalog = [], lookup = new Map(), modal = document.getElementById("gearCalc");
  const fmt = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 2 });
  let date = "";
  const key = s => s.toLowerCase().replace(/ё/g, "е").replace(/\s*\(№\s*[\d/]+\)\s*$/, "")
    .replace(/(\d),(\d)/g, "$1.$2").replace(/[\s–-]/g, "");
  const url = item => "https://rf4-map.ru/shops/fishing/" + encodeURIComponent(item.slug);

  async function load() {
    try {
      const data = await (await fetch("/shop.json")).json();
      date = data.date.split("-").reverse().join(".");
      for (const [kind, slug, brand, models] of data.series) {
        for (const [index, [model, price, image]] of models.entries()) {
          const item = { kind, slug, model, name: brand + " " + model, price, image, id: catalog.length };
          item.level = data.levels?.[slug]?.[index] ?? null;
          if (kind === "rod") item.rodType = data.rodTypes?.[slug];
          catalog.push(item);
          for (const name of new Set([item.name, model])) {
            const id = kind + "|" + key(name);
            if (lookup.has(id) && lookup.get(id) !== item) lookup.set(id, null);
            else lookup.set(id, item);
          }
        }
      }
    } catch { date = ""; }
  }
  function match(kind, name) {
    const model = kind === "line" ? name.replace(/,\s*[\d.,]+\s*мм.*$/i, "") : name;
    const models = new Set((kind === "hook" ? model.split(/\s+\+\s+/) : [model]).map(key));
    return models.size === 1 ? lookup.get(kind + "|" + [...models][0]) : null;
  }
  const shapes = {
    rod: "M5 34 31 5l5 4M9 29l3 3m5-13 3 3m6-13 3 3M5 34l5-6",
    reel: "M8 5h20l-5 5v6M13 25a9 9 0 1 0 18 0 9 9 0 1 0-18 0m9 0-13 4-4-5M8 13h8v9H8z",
    hook: "M24 7a3 3 0 1 1 6 0 3 3 0 1 1-6 0m3 3v15a10 10 0 0 1-20 0l1-8 5 6",
    line: "M7 10q13-9 26 0v20q-13 9-26 0zM7 10q13 9 26 0M8 16q12 7 24 0M8 21q12 7 24 0M8 26q12 7 24 0",
    leader: "M11 9a3 3 0 1 0-6 0 3 3 0 1 0 6 0m0 0h12a12 12 0 1 1-12 12c0-9 14-9 14 0v7m-2 2 2-2 3 3-3 5-3-5z"
  };
  function lineOptions(name) {
    const prefix = key(name);
    return catalog.filter(x => x.kind === "line" && key(x.model).startsWith(prefix));
  }
  function example(kind, name) {
    if (kind === "leader") {
      const slug = /плет[её]ный шнур/i.test(name) ? "syberia-carp-braid-leader" :
        /флюорокарбон/i.test(name) ? "simmons-pure-fcarbon-leader-fd" :
        /нейлон/i.test(name) ? "syberia-carp-mono-leader" : null;
      return slug && catalog.find(x => x.slug === slug);
    }
    if (kind === "line" && /\d+lb$/i.test(key(name))) {
      return lineOptions(name)[0];
    }
    return null;
  }
  function icon(kind, item, name = "") {
    const fallback = '<svg viewBox="0 0 40 40"><path d="' + (shapes[kind] || shapes.line) + '"/></svg>';
    const hash = item?.image || example(kind, name)?.image;
    const image = hash ? '<img alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" data-asset="' +
      '/assets/gear/' + hash + '.webp" onerror="this.remove()">' : "";
    const hint = !item && hash ? ' title="Значок типа снасти. Точная модель не указана"' : "";
    return '<span class="gear-icon" aria-hidden="true"' + hint + '>' + image + fallback + '</span>';
  }
  function parts(p) {
    return slots.map(([kind, label]) => {
      const value = p.values[kind]?.text?.trim() || "";
      const scan = p.rod?.[kind === "rod" ? "name" : kind] || "";
      const name = kind === "leader" && scan ? scan : value || scan;
      // Несколько одинаковых крючков требуют одной позиции в списке покупок.
      const item = match(kind, name);
      return { kind, label, name, item };
    });
  }
  function sumPrices(known) {
    return known.reduce((n, i) => n + Math.round(i.price * 100), 0) / 100;
  }
  function total(items) {
    const known = items.filter(Boolean);
    if (!known.length) return "Цена неизвестна";
    return (known.length === items.length ? "Итого" : "За " + known.length + " из " + items.length) +
      " · " + fmt.format(sumPrices(known)) + " серебра";
  }
  function priceRow({kind, label, name, item}, minimum = false) {
    const hint = minimum ? "Самый дешёвый вариант лески · " + item.name + " · " : "";
    const price = item ? '<a href="' + url(item) + '" target="_blank" rel="noopener" title="' + esc(hint) +
      'Цена в серебре · RF4Map, ' + date + '">' + (minimum ? "от " : "") + fmt.format(item.price) + '</a>' :
      '<span class="muted">—</span>';
    return '<div class="gear-row">' + icon(kind, item, name) + '<div><small>' + label + '</small><strong>' +
      esc(name) + '</strong></div>' + price + '</div>';
  }
  function guideRow(kind, name) {
    const item = match(kind, name);
    const cheapest = !item && kind === "line" && /\d+lb$/i.test(key(name))
      ? lineOptions(name).sort((a, b) => a.price - b.price)[0] : null;
    return priceRow({kind, label: LABELS[kind], name: item?.name || name, item: item || cheapest}, !!cheapest);
  }
  function pricedRows(p) {
    return parts(p).filter(r => r.name && !/^[-—]$/.test(r.name));
  }
  function price(p) {
    const known = pricedRows(p).map(r => r.item).filter(Boolean);
    return known.length ? sumPrices(known) : Infinity;
  }
  const costCache = new WeakMap();
  function requirements(p) {
    if (!costCache.has(p)) {
      const rows = pricedRows(p);
      const pair = rows.filter(r => r.kind === "rod" || r.kind === "reel");
      const levels = pair.map(r => r.item?.level);
      const full = rows.some(r => r.kind === "line") && rows.every(r => r.item);
      costCache.set(p, {
        level: Math.max(0, ...levels.map(n => n || 0)),
        levelsKnown: levels.length === 2 && levels.every(n => n != null),
        price: full ? sumPrices(rows.map(r => r.item)) : null,
      });
    }
    return costCache.get(p);
  }
  function quote(p) {
    const rows = pricedRows(p);
    const html = rows.map(row => priceRow(row)).join("");
    return '<div class="gear-list">' + html + '<div class="gear-sum"><b>' + total(rows.map(r => r.item)) +
      '</b><button class="linkbtn" data-calc="' + esc(p.id) + '">Рассчитать</button></div></div>';
  }

  function open(p) {
    const rows = parts(p);
    modal.innerHTML = '<form method="dialog"><button class="btn ghost sm">Закрыть</button></form>' +
      '<h2 id="calcTitle">Стоимость снасти</h2><p class="muted">Цены в серебре по каталогу ' +
      '<a href="https://rf4-map.ru/shops/fishing" target="_blank" rel="noopener">RF4Map</a> на ' + date +
      '. Выберите недостающие модели. Изменения действуют только в этом расчёте.</p>' +
      rows.map(({ kind, label, name, item }) => {
        const options = catalog.filter(x => x.kind === kind).map(x =>
          '<option value="' + x.id + '"' + (x === item ? " selected" : "") + '>' +
          esc(x.name) + " · " + fmt.format(x.price) + '</option>').join("");
        return '<label>' + icon(kind, item) + '<span>' + label + '</span><select><option value="">' +
          esc(name ? name + " · без цены" : "Не учитывать") + '</option>' + options + '</select></label>';
      }).join("") + '<output></output>';
    const update = () => {
      const selected = [...modal.querySelectorAll("select")].map((s, i) =>
        s.value ? catalog[s.value] : rows[i].name ? null : undefined);
      modal.querySelector("output").textContent = total(selected.filter(x => x !== undefined));
      modal.querySelectorAll(".gear-icon").forEach((el, i) => {
        el.outerHTML = icon(rows[i].kind, selected[i], rows[i].name);
      });
    };
    modal.onchange = update;
    update();
    modal.showModal();
  }
  return { load, parts, price, quote, open, icon, match, guideRow, requirements };
})();
