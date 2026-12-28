"""Evaluate review-only shifted ASCII proposals against fixed glyph positions."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
import math
from pathlib import Path

MANIFEST = 'e26049d5ebd0836cc83636239f2cd9ac74841f8349854ee9593e3a85d550db15'


def read(folder):
    data = (folder/'truth.json').read_bytes()
    if sha256(data).hexdigest()!=MANIFEST:
        raise ValueError('Manifest digest mismatch')
    docs = json.loads(data)
    actual = {p.name:sha256(p.read_bytes()).hexdigest() for p in (folder/'pdfs').glob('*.pdf')}
    if actual!={d['id']+'.pdf': d['sha256'] for d in docs}:
        raise ValueError('PDF inventory mismatch')
    return docs


def observed(folder, d):
    paths = [folder/(d['id']+ext) for ext in ('.layout.json','.pdf.layout.json')]
    path, = [p for p in paths if p.is_file()]
    p, = json.loads(path.read_bytes())['pages']
    if p['number']!=1 or abs(p['width']-540)>.1 or abs(p['height']-720)>.1:
        raise ValueError('Page dimensions changed')
    rows = []
    for w in p['words']:
        if w.get('hidden') or w.get('excluded'):
            continue
        rect = w['bbox']
        x,y = rect['x']+rect['w']/2,rect['y']+rect['h']/2
        if not math.isfinite(x+y):
            raise ValueError('Invalid word coordinates')
        rows.append((x,y,w['text']))
    outputs = []
    for c in d['cells']:
        l,t,r,b = c['box']
        words = sorted((x,s) for x,y,s in rows if l<=x<r and t<=y<b)
        unique = len({x for x,s in words})==len(words)
        outputs.append(''.join(''.join(s.split()) for x,s in words) if unique else None)
    return outputs


def locate(cells, flags):
    assigned = defaultdict(list)
    outside = 0
    if not isinstance(flags,list):
        raise ValueError('Expected one flag list per page')
    for flag in flags:
        x,y = flag['x'],flag['y']
        src,dest = flag['original'],flag['proposed']
        if (flag['page']!=1 or not math.isfinite(x+y) or
            not isinstance(src,str) or len(src)!=1 or 0xD800<=ord(src)<=0xDFFF or
            (dest is not None and
             not (isinstance(dest,str) and len(dest)==1 and '0'<=dest<='9'))):
            raise ValueError(f'Bad flag record {flag}')
        positions = []
        for i,c in enumerate(cells):
            l,t,r,b = c['box']
            if not (l<=x<r and t<=y<b):
                continue
            edges = c['edges']
            positions.extend((i,j) for j in range(len(c['value'])) if edges[j]<=x<edges[j+1])
        if len(positions)==1:
            assigned[positions[0]].append(flag)
        else:
            outside += 1
    return assigned, outside


def evaluate(d, flags, before):
    cells = d['cells']
    assigned, outside = locate(cells,flags)
    counts = Counter(pages=1, flags=len(flags), outside=outside)
    for i,c in enumerate(cells):
        truth, raw = c['value'], c['metadata']
        kind = c['kind']
        counts[kind+'s'] += 1
        counts[kind+'_corrupted'] += raw!=truth
        counts[kind+'_before_exact'] += before[i]==truth
        counts[kind+'_before_matches_metadata'] += before[i]==raw
        proposal = list(raw)
        found = False
        targeted = False
        for j,(real,initial) in enumerate(zip(truth,raw,strict=True)):
            bad = real!=initial
            digit = '0'<=real<='9'
            role = ('altered_' if bad else 'sound_') + ('digit' if digit else 'label' if kind=='label' else 'symbol')
            if digit and bad:
                code = 'alpha' if initial.isalpha() else 'punct'
                counts[code+'_digits'] += 1
                counts[code+'_digit_flagged'] += bool(assigned[i,j])
            matches = assigned[i,j]
            counts[role+'s'] += 1
            counts[role+'_flagged'] += bool(matches)
            counts['duplicate_flags'] += max(0,len(matches)-1)
            counts['source_mismatch'] += sum(m['original']!=initial for m in matches)
            found |= bool(matches)
            targeted |= digit and bad and bool(matches)
            if len(matches)!=1 or matches[0]['original']!=initial:
                continue
            value = matches[0]['proposed']
            if value is None or value==initial:
                continue
            proposal[j] = value
            if digit and bad:
                key = 'correct_repairs' if value==real else 'wrong_repairs'
                counts[key] += 1
                counts[code+'_'+key] += 1
            else:
                counts[role+'_damage'] += 1
        counts[kind+'_with_flag'] += found
        if kind=='amount':
            counts['amount_with_altered_digit_flag'] += targeted
            counts['amount_corrupted_recoverable'] += raw!=truth and ''.join(proposal)==truth
        counts[kind+'_metadata_plus_proposals_exact'] += ''.join(proposal)==truth
    indexed = sum(v for k,v in counts.items() if k.endswith('_flagged') and not k.startswith(('alpha_', 'punct_')))
    if indexed+counts['duplicate_flags']+outside != len(flags):
        raise ValueError('Flag accounting mismatch')
    for k in ('correct_repairs','wrong_repairs','altered_label_damage','sound_digit_damage',
              'sound_label_damage','sound_symbol_damage'):
        counts.setdefault(k,0)
    for code in ('alpha','punct'):
        for key in ('digits','digit_flagged','correct_repairs','wrong_repairs'):
            counts.setdefault(code+'_'+key,0)
    return counts


def report(folder, layouts, audit):
    docs = read(folder)
    if {d['id']+'.audit.json' for d in docs}!={p.name for p in audit.glob('*.audit.json')}:
        raise ValueError('Expected one .audit.json per PDF, including empty arrays')
    rows = defaultdict(Counter)
    for d in docs:
        flags = json.loads((audit/(d['id']+'.audit.json')).read_bytes())
        s = evaluate(d, flags, observed(layouts,d))
        for key in ('all','mode/'+d['mode'],'family/'+d['family'],'page/'+d['family']+'/'+d['mode']):
            rows[key].update(s)
    return {'manifest':MANIFEST,'counts':rows}


if __name__=='__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('folder',type=Path)
    cli.add_argument('--audit',type=Path, required=True)
    cli.add_argument('--layouts',type=Path, required=True)
    print(json.dumps(report(**vars(cli.parse_args())),sort_keys=True,indent=2))
