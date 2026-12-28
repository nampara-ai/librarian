// Compare a trusted native executable with the Node bindings built from
// the same revision. Supply directories containing local development parses.
// No layout, receipt or financial text is written to the console.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { isDeepStrictEqual } = require('node:util');
const [bin, pkg, ...folders] = process.argv.slice(2);
if (!folders.length) throw Error('Supply CLI, JS binding and layout folders');
const wasm = require(path.resolve(pkg));
const cli = (...args) => execFileSync(bin, ['records', ...args],
  {stdio:['ignore','pipe','pipe'], maxBuffer:128*1024*1024});
const insist = ok => { if (!ok) throw Error('Record parity check failed'); };
const checkBands = process.env.CHECK_BANDS === '1';
const counts = {layouts:0, tables:0, cells:0, checked_pdfs:0, observed:0, stale:0};
for(const dir of folders){
  for(const f of fs.readdirSync(dir).sort().filter(s=>s.endsWith('.layout.json'))){
    const filename = path.join(dir, f);
    const text = fs.readFileSync(filename,'utf8');
    const source = JSON.parse(text);
    const data = JSON.parse(cli(filename));
    const run = (content, bands) => JSON.parse(wasm.execute_json(JSON.stringify({
      schema_version:1, action:{type:'table_records', layout_json:content, expect_layout:data.layout_blake3,
        ...(bands ? {check_bands:true} : {})}
    })));
    const native = run(text, false);
    insist(native.status==='ok' && isDeepStrictEqual(data,native.result));
    insist(data.source_blake3 === source.source_blake3);
    const original = source.document.elements.filter(e=>e.role==='table');
    insist(original.length===data.tables.length);
    for(const [i,t] of data.tables.entries()){
      const e = original[i];
      const cells=t.records.flatMap(r=>r.cells);
      const byAnchor=(a,b)=>a.row-b.row || a.col-b.col;
      insist(t.page===e.page && t.element===e.id &&
        isDeepStrictEqual(cells,[...(e.cells||[])].sort(byAnchor)));
      counts.tables++;
      counts.cells+=cells.length;
    }
    if(checkBands && source.document.format==='pdf'){
      const view = JSON.parse(cli(filename,'--check-bands','--expect-layout',data.layout_blake3));
      const portable = run(text,true);
      insist(portable.status==='ok' && isDeepStrictEqual(view,portable.result));
      counts.checked_pdfs++;
      for(const [i,t] of view.tables.entries()){
        if(t.band) counts.observed++;
        insist(isDeepStrictEqual(t.records,data.tables[i].records));
      }
    }
    const reject = run(text+'\n',false);
    insist(reject.status==='error' && reject.code==='invalid_layout');
    let rejected=false;
    try{ cli(filename,'--expect-layout','0'.repeat(64)); }
    catch(e){rejected=Boolean(e.status && !e.stdout.length && e.stderr.toString().includes('Layout digest differs'));}
    insist(rejected);
    counts.stale++;
    counts.layouts++;
  }
}
insist(counts.layouts>0 && counts.cells>0);
console.log(JSON.stringify(counts));
