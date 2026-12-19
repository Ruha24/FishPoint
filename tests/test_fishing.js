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

test("Актуальность считает точки за неделю, даже если в ленте другой период",()=>{
  const wb={slug:"one"};
  const spot={waterbody:wb.slug,coord:"24:59",posts:[post(1,2),post(2,3)]};
  const grounds=ctx.fishingIndex({spots:[spot,
    {...spot,coord:"30:50",posts:[post(3,7)]},
    {...spot,coord:"30:51",posts:[post(4,8)]},
    {...spot,coord:"30:52",posts:[{...post(5,1),species:["Карп кои"]}]},
    {...spot,waterbody:"two"}, {...spot,coord:""}]});
  const c={...ctx,DB:{grounds},S:{tab:"spots",days:1},esc:String};
  vm.runInNewContext(source,c);
  const html=c.groundsButton(wb,"Карп",now);
  assert.match(html,/data-grounds="Карп" data-lake="one"/);
  assert.match(html,/Актуальность точек.*2 за неделю/);
  assert.match(html,/координатами — 3/);
  assert.match(c.groundsButton(wb,"Карп",now+8*DAY),/0 за неделю/);
  assert.equal(c.S.days,1);
  c.S.tab="cafe";
  const order={fish:"Карп",price:"30"};
  assert.match(c.orderActions(order,wb,false,now),/Где ловить.*· 2/);
  assert.doesNotMatch(c.orderActions(order,wb,true,now),/data-grounds/);
});

test("Из ленты и кафе открываются одни точки по рейтингу с условиями из последнего поста",()=>{
  const spot={id:"aa",waterbody:"one",coord:"23:50",posts:[post(1,0)]};
  const best={...spot,id:"bb",coord:"24:59",posts:[post(2,0.2,"А"),post(3,1,"Б"),post(4,2,"В")]};
  best.posts[0].values.bait={text:"Мёд"};
  best.posts[1].values.bait={text:"Клубника"};
  const grounds=ctx.fishingIndex({spots:[spot,best,{...spot,id:"cc",waterbody:"two"}]});
  const list={}, title={}, dialog={showModal(){this.open=true}};
  const nodes={"#grounds":dialog,"#groundsTitle":title,"#groundsList":list};
  const c={...ctx,DB:{grounds,fishName:String,wbMap:{one:{name:"Медное"}}},S:{tab:"spots"},
    $:id=>nodes[id],esc:String,postDate:{format:String},Date:{now:()=>now-DAY},clockOffset:DAY};
  vm.runInNewContext(source,c);
  c.showGrounds("one","Карп");
  assert.equal(dialog.open,true);
  assert.equal(title.textContent,"Актуальность точек · Карп");
  assert.doesNotMatch(list.innerHTML,/заказ|Клубника/);
  assert.match(list.innerHTML,/Медное · 2.*24:59.*Мёд.*data-post="2".*23:50.*Другие водоёмы · 1/s);
  assert.ok(list.innerHTML.includes(ctx.activity(best.posts,now).score+" / 100"));
  const targets=()=>list.innerHTML.match(/data-sid="[^"]+" data-post="[^"]+"/g);
  const rows=targets();
  assert.match(list.innerHTML,/data-ground-id="bb".*data-copy="24:59".*Посты точки/s);
  c.S.tab="cafe";
  c.showGrounds("one","Карп");
  assert.equal(title.textContent,"Где ловить · Карп");
  assert.match(list.innerHTML,/сверьте с заказом/);
  assert.deepEqual(targets(),rows);
  assert.doesNotMatch(list.innerHTML,/data-ground-id/);
});

test("Карточка точки фильтрует посты, кнопки копирования и последнего поста действуют отдельно",()=>{
  const events={}, calls=[];
  const c={...ctx,
    $:id=>({addEventListener:(type,fn)=>{events[id+type]=fn}}),
    copyText:value=>calls.push(["copy",value]),
    openClickedPost:target=>{
      if (!target.closest("[data-post]")) return false;
      calls.push(["post"]); return true;
    },
    selectFishSpot:id=>calls.push(["filter",id]),
  };
  vm.runInNewContext(source,c);
  c.connectGrounds();
  for (const action of ["[data-copy]","[data-post]",".coord",".ground-filter"]) {
    events["#groundsListclick"]({target:{closest:selector=>{
      if(selector==="[data-ground-id]") return {dataset:{groundId:"tunguska:57-116"}};
      return selector===action ? {dataset:{copy:"57:116"}} : null;
    }}});
  }
  assert.deepEqual(calls,[["copy","57:116"],["post"],["filter","tunguska:57-116"],["filter","tunguska:57-116"]]);
});

test("Отбор сохраняет вид, период и поиск, различает водоёмы с одинаковыми координатами",()=>{
  const app=fs.readFileSync(path.join(__dirname,"../web/app.js"),"utf8");
  const a={id:"one:57-116",waterbody:"one",coord:"57:116",posts:[post(1,1),post(2,7),
    {...post(3,1),species:["Карп кои"]}]};
  const b={...a,id:"two:57-116",waterbody:"two",posts:[post(4,1)]};
  const db={spots:[a,b,{...a,id:"one:57-1160",coord:"57:1160",posts:[post(5,1)]}]};
  db.grounds=ctx.fishingIndex(db);
  const S={wbs:["one"],tab:"spots",view:"fish",q:"мёд",days:3,fish:[],flags:[]};
  const before=JSON.stringify(S);
  const c={...ctx,DB:db,S,Date:{now:()=>now},$:()=>({}),render:()=>{}};
  const slice=(start,end)=>app.slice(app.indexOf(start),app.indexOf(end,app.indexOf(start)));
  vm.runInNewContext([slice("let openFish = null","/* ---------- кафе"),
    slice("function postPasses(","function postFiltersActive("),'openFish="Карп";'].join("\n"),c);
  const ids=()=>db.spots.filter(s=>c.spotPasses(s)).flatMap(s=>s.posts.filter(p=>c.postPasses(p,s,[])).map(p=>p.id));
  c.selectFishSpot(a.id);
  assert.deepEqual(ids(),[1]);
  c.selectFishSpot(b.id);
  assert.deepEqual(ids(),[4]);
  c.selectFishSpot(null);
  assert.deepEqual(ids(),[1,3,5]);
  assert.equal(JSON.stringify(S),before);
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
