"""Post-hoc diagnostic. Requires the private original files, annotations and errata."""
from pathlib import Path
import json,copy,sys,fitz
import score as s

def audit(group,run,specs,region):
    totals={k:0 for k in ['grid','printed_scope','corrected']}
    for r,spec in zip(specs,region,strict=True):
        text,tables,_=s.extract(group,r,run)
        tables_with_y=[]
        if run=='reference':
            with fitz.open(Path(group)/'pdfs'/(r['id']+'.pdf')) as pdf:
                page=pdf[r['page']-1]
                for table,t in zip(tables,page.find_tables().tables,strict=True):
                    tables_with_y.append((table,(t.bbox[1]+t.bbox[3])/(2*page.rect.height)))
        else:
            doc=json.loads((Path('out')/run/group/(r['id']+'.layout.json')).read_bytes())['document']
            height=next(p['height'] for p in doc['pages'] if p['number']==r['page'])
            for t in doc['elements']:
                if t['role']=='table' and t['page']==r['page']:
                    b=t['bbox'];tables_with_y.append((t['cells'],(b['y']+b['h']/2)/height))
        all_rows=list(s.rows(tables))
        for i,(label,*values) in enumerate(r['rows']):
            lo,hi=next((lo,hi) for end,lo,hi in spec['ranges'] if i<end)
            local=list(s.rows([tbl for tbl,y in tables_with_y if lo<=y<=hi]))
            def score(grids):
                return s.rowcheck(r,label,values,[],grids,True)['grid']
            totals['grid']+=score(all_rows)
            for row,column,original,correct in spec.get('errata',[]):
                if i==row:
                    assert values[column]==original
                    values[column]=correct
            totals['corrected']+=score(all_rows)
            totals['printed_scope']+=score(local)
    return totals
if __name__=='__main__':
    ranges=json.loads(Path('papers/scopes.json').read_text())
    result={}
    for run in ['reference','24a91c8-replay','e706772-replay','005f9d4-fast','894abf5-fast','9c409af-fast','fixed-fast','894abf5-select','894abf5-layout','894abf5-standard']:
        group='slicepapers' if run.endswith(('-select','-layout','-standard')) else 'papers'
        data=json.loads((Path(group)/'truth.json').read_text())
        result[run]={n:audit(group,run,data[start:start+3],ranges[start:start+3]) for n,start in [('A',0),('B',3)]}
    Path('results/scientific-audit.json').write_text(json.dumps(result,indent=2))
    for name,row in result.items():print(name,[sum(x[k] for x in row.values()) for k in ['grid','corrected','printed_scope']])
