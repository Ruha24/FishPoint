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
        for (const [model, price] of models) {
          const item = { kind, slug, name: brand + " " + model, price, id: catalog.length };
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
  function parts(p) {
    return slots.map(([kind, label]) => {
      const value = p.values[kind]?.text?.trim() || "";
      const scan = p.rod?.[kind === "rod" ? "name" : kind] || "";
      const name = kind === "leader" && scan ? scan : value || scan;
      // Несколько одинаковых крючков требуют одной позиции в списке покупок.
      const model = kind === "line" ? name.replace(/,\s*[\d.,]+\s*мм.*$/i, "") : name;
      const models = new Set((kind === "hook" ? model.split(/\s+\+\s+/) : [model]).map(key));
      const item = models.size === 1 ? lookup.get(kind + "|" + [...models][0]) : null;
      return { kind, label, name, item };
    });
  }
  function total(items) {
    const known = items.filter(Boolean);
    if (!known.length) return "Цена неизвестна";
    const sum = known.reduce((n, i) => n + Math.round(i.price * 100), 0) / 100;
    return (known.length === items.length ? "Итого" : "За " + known.length + " из " + items.length) +
      " · " + fmt.format(sum) + " серебра";
  }
  function quote(p) {
    const rows = parts(p).filter(r => r.name && !/^[-—]$/.test(r.name));
    const html = rows.map(({label, name, item}) => {
      const price = item ? '<a href="' + url(item) + '" target="_blank" rel="noopener" title="Цена в серебре · RF4Map, ' +
        date + '">' + fmt.format(item.price) + '</a>' : '<span class="muted">—</span>';
      return '<div class="gear-row"><span class="muted">' + label + '</span><strong>' +
        (name ? esc(name) : '<span class="muted">не указано</span>') + '</strong>' + price + '</div>';
    }).join("");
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
        return '<label>' + label + '<select><option value="">' +
          esc(name ? name + " · без цены" : "Не учитывать") + '</option>' + options + '</select></label>';
      }).join("") + '<output></output>';
    const update = () => {
      const selected = [...modal.querySelectorAll("select")].map((s, i) =>
        s.value ? catalog[s.value] : rows[i].name ? null : undefined);
      modal.querySelector("output").textContent = total(selected.filter(x => x !== undefined));
    };
    modal.onchange = update;
    update();
    modal.showModal();
  }
  return { load, parts, quote, open };
})();
