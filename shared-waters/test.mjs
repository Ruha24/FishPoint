import { DatabaseSync } from 'node:sqlite';
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { serve,aggregate } from './api.mjs';
const memory=new DatabaseSync(':memory:');
memory.exec(readFileSync(new URL('schema.sql',import.meta.url),'utf8'));
const db={
  prepare(sql) {
    const query=memory.prepare(sql);
    return {bind(...args){return {
      run:()=>({meta:query.run(...args)}),all:()=>({results:query.all(...args)})
    }}};
  }
};
const base='https://example.test/v1/waters';
const read=async()=>await (await serve(new Request(base),db)).json();
const vote=(id,samples,extra={})=>serve(new Request(base,{method:'POST',
  headers:{'Content-Type':'application/json'},body:JSON.stringify({key:id.repeat(64),samples,...extra})}),db);
const scene=(n,slug='kuori')=>[slug,'21:0:0:8:0',n];
assert.deepEqual(await read(),{schema:1,entries:[]});
assert.equal((await vote('a',[scene(26500)],{name:'not allowed'})).status,400);
assert.equal((await vote('a',[scene(26500,'bad')])).status,400);
assert.equal((await vote('a',[scene(0)])).status,400);
assert.equal((await vote('a',[scene(26500),scene(26503)])).status,200);
assert.equal((await vote('a',[scene(26500)])).status,429);
assert.equal((await read()).entries[0][3],1);
await vote('b',[scene(26600)]);
await vote('c',[scene(26400)]);
assert.deepEqual((await read()).entries,[[...scene(26503),3]]);
await vote('d',[scene(26500,'sura')]);
assert.equal((await read()).entries.length,2);
await vote('d',[]);
memory.exec('UPDATE contributions SET changed=changed-10');
await vote('c',[scene(26500,'belaya')]);
assert.equal((await read()).entries[0][3],2);
await vote('a',[]);
assert.equal((await read()).entries[0][3],1);
assert.equal(memory.prepare("SELECT count(*) n FROM contributions").get().n,2);
memory.exec('UPDATE contributions SET changed=0');
assert.deepEqual((await read()).entries,[]);
assert.equal(aggregate([{owner:'x',sample:JSON.stringify([scene(26000),scene(26400),scene(26800)])}]).length,2);
console.log("Shared waters API tests passed");
