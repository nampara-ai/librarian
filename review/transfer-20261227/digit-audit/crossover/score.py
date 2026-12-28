"""Measure flags against individual authored glyph advances."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tempfile

LOCK='cf8623daecbde866400d6c899d87f168f7fe8dc74cf387d024b89bf3c3dbec60'


def read(root):
    data = (root/'key.json').read_bytes()
    if sha256(data).hexdigest()!=LOCK:
        raise ValueError('Changed manifest')
    docs = json.loads(data)
    if {p.stem:sha256(p.read_bytes()).hexdigest() for p in (root/'pdfs').glob('*.pdf')} != {
            k:v['sha256'] for k,v in docs.items()}:
        raise ValueError('PDF inventory mismatch')
    return docs


def measure(doc, audit, counts, confusions):
    mode, face = doc['mode'],doc['face']
    common = [mode,mode+'/'+face]
    if isinstance(audit,list):
        flags = audit
        extra = dict(unverified_coverage=1)
    else:
        p, = audit['pages']
        flags = audit['findings']
        if p['page']!=1 or p['skipped'] is not None or p['flagged']!=len(flags):
            raise ValueError('Invalid page coverage')
        if len({f['index'] for f in flags})!=len(flags):
            raise ValueError('Duplicate source index')
        extra = {k:p[k] for k in ('native_digits','sampled','decisive')}
    found = {}
    outside = 0
    for f in flags:
        if f['page']!=1:
            raise ValueError('Unexpected page')
        hits = [(i,k) for i,c in enumerate(doc['cells']) if c['base']-15<=f['y']<c['base']+10
                for k,(l,r) in enumerate(zip(c['edges'],c['edges'][1:])) if l<=f['x']<r]
        if not hits:
            outside += 1
            continue
        hit, = hits
        if hit in found:
            raise ValueError('Duplicate glyph')
        found[hit] = f
    for key in common:
        counts[key].update(dict(pages=1,flagged=len(flags),outside=outside,**extra))
    trans = str.maketrans('0123456789',doc['digits'])
    for i,c in enumerate(doc['cells']):
        size = str(c['size'])
        s = Counter(amounts=1)
        for k,real in enumerate(c['text']):
            f = found.get((i,k))
            old = real.translate(trans)
            if f and f['original']!=old:
                raise ValueError('Unexpected original at glyph center')
            if not real.isdigit():
                s['symbol_flags'] += int(bool(f))
                continue
            wrong = real!=old
            s['printed_digits'] += 1
            s['wrong_digits'] += wrong
            s['sound_digits'] += not wrong
            s['good_digits_flagged'] += bool(f) and not wrong
            s['missed_bad_digits'] += wrong and not f
            if f:
                guess = f['proposed']
                if wrong:
                    s['correct_suggestions' if guess==real else 'incorrect_suggestions_on_bad_digits'] += 1
                else:
                    confusions[mode+'/'+face+'/'+size][real+' to '+str(guess)] += 1
        s['affected'] += s['wrong_digits']>0
        s['any_correct_support'] += s['correct_suggestions']>0
        s['all_errors_supported'] += (s['wrong_digits']>0 and s['correct_suggestions']==s['wrong_digits']
                                      and not s['good_digits_flagged'] and not s['symbol_flags'])
        s['clean_amounts_flagged'] += not s['affected'] and bool(s['good_digits_flagged']+s['symbol_flags'])
        for key in common+[mode+'/'+size,mode+'/'+face+'/'+size]:
            counts[key].update(s)


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('root',type=Path)
    ap.add_argument('source',type=Path,help='audit folder or Librarian executable')
    ap.add_argument('pdfium',type=Path,nargs='?')
    a=ap.parse_args()
    counts,confusions = defaultdict(Counter),defaultdict(Counter)
    with tempfile.TemporaryDirectory() as library:
        for name,doc in read(a.root).items():
            if a.pdfium:
                cmd=[a.source.resolve(),'--library',library,'audit-digits',
                     a.root/'pdfs'/(name+'.pdf'),'--pdfium',a.pdfium.resolve()]
                result = subprocess.check_output(cmd,timeout=60)
            else:
                result = (a.source/(name+'.audit.json')).read_bytes()
            measure(doc,json.loads(result),counts,confusions)
    print(json.dumps(dict(key=LOCK,counts=counts,false_alarms=confusions),sort_keys=True,indent=2))


if __name__=='__main__':
    main()
