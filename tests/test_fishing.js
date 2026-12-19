// node --test tests/test_fishing.js
const { test } = require("node:test");
const assert = require("node:assert/strict");
const vm = require("node:vm");
const fs = require("node:fs");
const path = require("node:path");
const source = fs.readFileSync(path.join(__dirname, "../web/fishing.js"), "utf8");
const DAY = 86400000, now = 1767100000000;
const ctx = {DAY, norm:s=>String(s??"").toLowerCase(), S:{}, DB:{}, fishKey:s=>s.toLowerCase(),
  cafeSilver:s=>Number(s.replace(",", "."))};
vm.runInNewContext(source,ctx);
const post = (id,age,author) => ({id, _ts:now-age*DAY, values:{author:{text:author}},species:["Карп"]});
test("Разные авторы и даты усиливают сигнал, давние посты теряют вес",()=>{
  const base = ctx.activity([post(1,0,"@Рыбак")],now);
  const same = ctx.activity([post(1,0,"@Рыбак"),post(2,0,"Рыбак")],now);
  const diff = ctx.activity([post(1,0,"@Рыбак"),post(2,2,"Другой")],now);
  assert.equal(base.score,60);
  assert.equal(same.authors,1);
  assert.ok(base.score < same.score && same.score < diff.score);
  assert.equal(ctx.activity([post(1,3)],now).score,30);
  assert.equal(ctx.activity([post(1,-1)],now).score,0);
  assert.equal(ctx.activity(Array.from({length:50},(_,i)=>post(i,i%6,"user"+i)),now).score,100);
});
test("Подбор по виду рыбы и водоёму исключает ошибочные координаты",()=>{
  const spot = {coord:"24:59",waterbody:"one",map:{fx:.3,fy:1},posts:[post(1,1)]};
  const bad={...spot,map:{fx:.2,fy:-.1}};
  ctx.DB.grounds=ctx.fishingIndex({spots:[spot,bad,{...spot,waterbody:"two",posts:[post(2,8)]}]});
  assert.equal(ctx.validMarker(bad),false);
  assert.equal(ctx.DB.grounds.get("карп").length,2);
  assert.equal(ctx.orderGrounds({slug:"one"},"КАРП",now).fresh,1);
  assert.equal(ctx.orderGrounds({slug:"two"},"Карп",now).fresh,0);
  assert.equal(ctx.orderGrounds({slug:"one"},"Карп кои",now).count,0);
});
test("Цена за штуку, срочность, наличие постов за неделю, истёкшие заказы",()=>{
  const a={fish:"Карп",details:"3 шт · от 189 г",price:"4,35",expires:now+5};
  const b={fish:"Щука",details:"1 шт.",price:"3",expires:now+1};
  const c={...b,expires:now-1};
  const wb={slug:"one"};
  ctx.DB.grounds=new Map([["карп",[{s:{waterbody:wb.slug},latest:now}]]]);
  assert.equal(ctx.unitPrice(a),4.35/3);
  assert.equal(ctx.unitPrice({...a,details:"от 3 кг"}),null);
  for(const [sort,first] of Object.entries({time:b,unit:b,fresh:a})){
    ctx.S.cafeSort=sort;
    const items=ctx.sortOrders([c,a,b],wb,now);
    assert.equal(items[0],first);
    assert.equal(items.at(-1),c);
  }
});
