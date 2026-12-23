// Same handler for D1 and the local SQLite service. No logs, account names or
// per-installation keys are returned to readers.
const allowed = new Set(('strafnoi_prud vyunok komarinoe losinoe belaya old_burg kuori bear volkhov ' +
  'donets sura ladoga amber archipelago ahtuba copper tunguska yama norway').split(' '));
const shape = /^[1-9][0-9]{0,4}:[01]:[0-9]{1,3}:[0-9]{1,3}:[01]$/;
const limit = 12288;
const ttl = 90 * 86400;
const response = (obj,status=200) => Response.json(obj,{status,headers:{
  'cache-control':'no-store','x-content-type-options':'nosniff'
}});

function valid(row) {
  return Array.isArray(row) && row.length===3 && typeof row[0]==='string' &&
    allowed.has(row[0]) && typeof row[1]==='string' && shape.test(row[1]) &&
    Number.isInteger(row[2]) && row[2]>=10000 && row[2]<=10000000;
}

// Keep neighbouring visits together. The first point anchors the group, so
// adding more samples cannot bridge an arbitrarily large gap by chaining.
export function aggregate(contributions) {
  const byShape=new Map();
  for (const {owner,sample} of contributions) {
    for (const [slug,form,n] of JSON.parse(sample)) {
      if(!byShape.has(form)) byShape.set(form,[]);
      byShape.get(form).push({owner,slug,n});
    }
  }
  const entries=[];
  for (const [form,points] of byShape) {
    points.sort((a,b)=>a.n-b.n);
    for(let i=0;i<points.length;) {
      const start=points[i].n, until=start+Math.max(500,Math.min(2500,Math.floor(start/70)));
      const votes=new Map();
      while(i<points.length && points[i].n<=until) {
        const {owner,slug,n}=points[i++];
        if(!votes.has(slug)) votes.set(slug,new Map());
        votes.get(slug).set(owner,n);
      }
      // Preserve competing names. Clients must abstain if more than one matches.
      for (const [slug,owners] of votes) {
        const values=[...owners.values()].sort((a,b)=>a-b);
        entries.push([slug,form,values[Math.floor(values.length/2)],owners.size]);
      }
    }
  }
  return entries.sort((a,b)=>b[3]-a[3] || a[1].localeCompare(b[1]) || a[2]-b[2] || a[0].localeCompare(b[0]));
}

async function submit(req,db,now) {
  if(req.headers.get('content-type')?.split(';')[0]!=='application/json') return response({error:'json'},415);
  if(Number(req.headers.get('content-length'))>limit) return response({error:'limit'},413);
  let body;
  try {
    let data=new Uint8Array(limit), used=0;
    for await(const part of req.body) {
      if(part.length+used>limit) return response({error:'limit'},413);
      data.set(part,used); used+=part.length;
    }
    body=JSON.parse(new TextDecoder().decode(data.subarray(0,used)));
  } catch {return response({error:'json'},400);}
  if(!body || Object.keys(body).sort().join(',')!=='key,samples' ||
     typeof body.key!=='string' || !/^[0-9a-f]{64}$/.test(body.key) ||
     !Array.isArray(body.samples) || body.samples.length>192 || !body.samples.every(valid))
    return response({error:'invalid'},400);
  const bytes=await crypto.subtle.digest('SHA-256',new TextEncoder().encode(body.key));
  const owner=Array.from(new Uint8Array(bytes),b=>b.toString(16).padStart(2,'0')).join('');
  if(!body.samples.length) {
    await db.prepare('DELETE FROM contributions WHERE owner=?').bind(owner).run();
    return response({ok:true});
  }
  const sample=JSON.stringify(body.samples);
  // One atomic replacement per installation. Corrections retract the old label.
  const result=await db.prepare(
    'INSERT INTO contributions (owner,sample,changed) SELECT ?,?,? '+
    'WHERE (SELECT count(*) FROM contributions WHERE changed>?)<120 '+
    'ON CONFLICT(owner) DO UPDATE SET sample=excluded.sample,changed=excluded.changed '+
    'WHERE contributions.changed<=?'
  ).bind(owner,sample,now,now-60,now-5).run();
  if(!result.meta.changes) return response({error:'retry'},429);
  await db.prepare('DELETE FROM contributions WHERE changed<?').bind(now-ttl).run();
  return response({ok:true});
}

export async function serve(req,db) {
  const url=new URL(req.url);
  if(url.pathname!=='/v1/waters' || url.search) return response({error:'route'},404);
  const now=Math.floor(Date.now()/1000);
  try {
    if(req.method==='POST') return await submit(req,db,now);
    if(req.method!=='GET') return response({error:'method'},405);
    const records=await db.prepare('SELECT owner,sample FROM contributions WHERE changed>=? ORDER BY changed DESC LIMIT 2001')
      .bind(now-ttl).all();
    if(records.results.length>2000) return response({error:'capacity'},503);
    const entries=aggregate(records.results);
    if(entries.length>4096) return response({error:'capacity'},503);
    return response({schema:1,entries});
  } catch {return response({error:'unavailable'},503);}
}
