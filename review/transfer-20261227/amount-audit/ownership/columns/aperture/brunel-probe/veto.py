"""Diagnostic second pass. Compare existing review proposals with whole bands."""
from hashlib import sha256
from pathlib import Path
import json
import sys

import pypdfium2 as pdfium

from benchmark import check, locate, points, read, select


def veto(bands, chars, sx, sy, reports):
    groups = [select(chars,b[3:7],sx,sy) for b in bands if b[-1]]
    numeric = {i for i,x,y,c in chars if c.isdecimal() or c in '-−+()'}
    taken = set()
    eligible = 0
    for i, report in enumerate(reports):
        members = set(report['cell']['indices'])
        hits = [g for g in groups if members & g]
        if members and len(hits)==1 and members <= hits[0]:
            eligible += 1
            if (hits[0] - members) & numeric:
                taken.add(i)
    return eligible, taken


def compare(detector, hashes, folder, target, reports, source, designed):
    by_key = {}
    docs=read(folder/'truth.json')
    for d in sorted(docs, key=lambda r:r.get('mode')!='row'):
        name = d['id']
        prior = read(reports / (name+'.json'))
        digest = sha256(json.dumps(prior,sort_keys=True,separators=(',',':')).encode()).hexdigest()
        check(hashes.get(name)==digest, 'unexpected reader JSON: '+name)
        values = prior['findings'] + prior['pages'][0]['unchanged']
        with pdfium.PdfDocument(source/(name+'.pdf')) as doc:
            p = doc[0]
            bands,sx,sy = locate(detector,p,4)
            chars = points(p)
            eligible,taken = veto(bands,chars,sx,sy,values)
            matched = {}
            for i,t in enumerate(d['targets']):
                wanted = select(chars,t.get('cell',t['rect']))
                for k in taken:
                    if wanted.intersection(values[k]['cell']['indices']):
                        matched[k] = [i,target[name,i]]
        result = dict(readings=len(values), eligible=eligible, vetoes=len(taken),
                      addresses=[matched.get(k) for k in sorted(taken)])
        if designed and d['mode']!='row':
            check(result==by_key[d['design']+'_row'], name)
            continue
        by_key[name] = result
    return by_key


if __name__ == '__main__':
    detector,grid,reserve,public,designed,rout,pout,aout = (Path(p).resolve() for p in sys.argv[1:])
    result = {}
    parity = read(grid/"parity.json")["equal_direct_and_cli_sha256"]
    for name,folder,grades,reports,source in [
        ('previous', grid/'public', grid/'replay/original.json', pout, public),
        ('reserve', grid/'reserve/public', grid/'reserve/results/original.json', rout, reserve),
        ('authored', grid/'generated', grid/'replay/generated.json', aout, designed)]:
        authored = name=='authored'
        rows = read(grades)
        prior = {(r['id'], r['index']):r['after'] for r in (rows['rows'] if authored else rows)}
        prefix = {'reserve':'reserve/original/', 'previous':'alt/original/',
                  'authored':'alt/generated/'}[name]
        hashes = {Path(k).stem:v for k,v in parity.items() if k.startswith(prefix)}
        result[name] = compare(detector,hashes,folder,prior,reports,source,authored)
    print(json.dumps(result, indent=2, sort_keys=True))
