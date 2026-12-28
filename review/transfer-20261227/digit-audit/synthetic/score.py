"""Position-aware audit. Print aggregate, mechanism and per-source metrics."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
import math
from pathlib import Path
import string

MANIFEST = 'e9a6cb9820c82f499e9ef8188036873742988bc4e60892293ba172990d091ea4'


def read(folder):
    data = (folder/'truth.json').read_bytes()
    if sha256(data).hexdigest() != MANIFEST:
        raise ValueError('Reference hash mismatch')
    docs = json.loads(data)
    paths = {d['id']+'.pdf': d['sha256'] for d in docs}
    actual = {p.name: sha256(p.read_bytes()).hexdigest() for p in (folder/'pdfs').glob('*.pdf')}
    if actual != paths:
        raise ValueError('PDF inventory mismatch')
    return docs


def observed(folder, source):
    files = [folder/(source['id']+suffix) for suffix in ('.layout.json','.pdf.layout.json')]
    path, = [f for f in files if f.is_file()]
    page, = json.loads(path.read_bytes())['pages']
    if page['number'] != 1 or any(abs(page[k]-v)>0.1 for k,v in zip(('width','height'),source['widths'])):
        raise ValueError(f'Page geometry mismatch in {path}')
    words = []
    for word in page['words']:
        if word.get('hidden') or word.get('excluded'):
            continue
        r = word['bbox']
        x = r['x'] + r['w']/2
        y = r['y'] + r['h']/2
        if not math.isfinite(x+y):
            raise ValueError('Invalid word coordinates')
        words.append((x,y,word['text']))
    seen = []
    for c in source['cells']:
        a,b,z,d = c['box']
        selected = sorted((x,s) for x,y,s in words if a<=x<z and b<=y<d)
        if len({x for x,s in selected}) != len(selected):
            seen.append(None)
        else:
            seen.append(''.join(''.join(s.split()) for x,s in selected))
    return seen


def isdigit(c):
    return isinstance(c, str) and len(c)==1 and c in string.digits


def locate(flags, cells):
    """Use a half-open horizontal advance interval and a fixed printed row."""
    if not isinstance(flags, list):
        raise ValueError('Audit output must be a JSON list')
    assigned = defaultdict(list)
    outside = 0
    for f in flags:
        x,y = f['x'],f['y']
        if not (math.isfinite(x) and math.isfinite(y) and f['page']==1 and
                isdigit(f['original']) and (f['proposed'] is None or isdigit(f['proposed']))):
            raise ValueError(f'Invalid flag: {f}')
        matches = []
        for i,c in enumerate(cells):
            l,t,r,b = c['box']
            if not (l <= x < r and t <= y < b):
                continue
            edges = c['edges']
            matches.extend((i,j) for j,v in enumerate(c['value'])
                           if isdigit(v) and edges[j] <= x < edges[j+1])
        if len(matches)!=1:
            outside += 1
        else:
            assigned[matches[0]].append(f)
    return assigned, outside


def evaluate(source, before, flags, after=None):
    cells = source['cells']
    assigned,outside = locate(flags, cells)
    scores = Counter(pages=1, amounts=len(cells), flags=len(flags), outside_digit=outside)
    for i,c in enumerate(cells):
        true, text = c['value'], c['metadata']
        flagged = False
        proposal = list(text)
        scores['negative_amounts'] += true.startswith(('(', '-'))
        scores['corrupted_amounts'] += true != text
        scores['before_exact'] += before[i]==true
        scores['before_metadata_match'] += before[i]==text
        if after is not None:
            scores['after_exact'] += after[i]==true
            scores['after_recovered'] += before[i]!=true and after[i]==true
            scores['after_lost'] += before[i]==true and after[i]!=true
        for j, (truth, original) in enumerate(zip(true,text,strict=True)):
            if not isdigit(truth):
                continue
            bad = truth != original
            matches = assigned.get((i,j),[])
            tagged = bool(matches)
            flagged |= tagged
            scores['wrong_digits' if bad else 'sound_digits'] += 1
            scores['hits' if bad else 'false_flags'] += tagged
            scores['missed' if bad else 'sound_untouched'] += not tagged
            scores['duplicate_flags'] += max(0,len(matches)-1)
            scores['source_mismatch'] += sum(f['original']!=original for f in matches)
            if len(matches)!=1 or matches[0]['original']!=original:
                continue
            value = matches[0]['proposed']
            if value is None or value==original:
                continue
            proposal[j] = value
            if bad:
                scores['correct_repairs' if value==truth else 'wrong_repairs'] += 1
            else:
                scores['damage'] += 1
        scores['hit_amounts' if true!=text else 'sound_amounts_flagged'] += flagged
        scores['missed_amounts' if true!=text else 'sound_amounts_untouched'] += not flagged
        scores['metadata_plus_proposals_exact'] += ''.join(proposal)==true
    if scores['flags'] != sum(scores[k] for k in ('outside_digit','duplicate_flags','hits','false_flags')):
        raise ValueError('Flag count mismatch')
    return scores


def report(folder, layouts, audit, after=None):
    docs = read(folder)
    expected = {d['id']+'.audit.json' for d in docs}
    if expected != {p.name for p in audit.glob('*.audit.json')}:
        raise ValueError('Require exactly one .audit.json per input, including empty lists')
    counts = defaultdict(Counter)
    for d in docs:
        flags = json.loads((audit/(d['id']+'.audit.json')).read_bytes())
        stats = evaluate(d, observed(layouts,d), flags, observed(after,d) if after else None)
        for key in ['all', 'family/'+d['family'], 'mode/'+d['mode'], 'page/'+d['family']+'/'+d['mode']]:
            counts[key].update(stats)
    for row in counts.values():
        for k in ('correct_repairs','wrong_repairs','damage','hits','missed','false_flags',
                  'sound_untouched','wrong_digits','sound_digits'):
            row.setdefault(k,0)
    return dict(manifest=MANIFEST, counts=counts)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('folder', type=Path)
    cli.add_argument('--layouts', type=Path, required=True)
    cli.add_argument('--audit', type=Path, required=True)
    cli.add_argument('--after', type=Path)
    print(json.dumps(report(**vars(cli.parse_args())), sort_keys=True, indent=2))
