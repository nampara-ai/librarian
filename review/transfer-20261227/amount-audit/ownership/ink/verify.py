"""Check the inventory and all PDF marks without using detector output."""
from collections import Counter
from pathlib import Path
import json
import subprocess
import sys

from generate import STYLES, digest, inspect

TRUTH='8669ed96ba1bf42ebfd1c28fcc334e95e02fc84c96758d7b59bad6c348dd9dcc'
PROOF='5efd80b09d7c18a9bb55126ccdf85bba13e0b0181ea0ee93bc8032185303ba8c'


def verify(root):
    labels=(root/'truth.json').read_bytes()
    evidence=(root/'proof.json').read_bytes()
    assert digest(labels)==TRUTH and digest(evidence)==PROOF
    docs=json.loads(labels)
    proof=json.loads(evidence)['documents']
    assert {p.stem for p in (root/'pdfs').glob('*.pdf')}==set(proof)
    assert len(docs)==len(proof)==6
    amounts=set()
    for d in docs:
        info=proof[d['id']]
        path=root/'pdfs'/(d['id']+'.pdf')
        raw=path.read_bytes()
        assert digest(raw)==info['sha256']
        assert inspect(raw,d['targets'],info['cells'])==info['fitz_gray_216']
        pgm=subprocess.check_output(['pdftoppm','-r','144','-singlefile','-gray',path])
        assert digest(pgm)==info['poppler_pgm_144']
        assert Counter(t['style'] for t in d['targets'])==Counter(STYLES*2)
        for t,item in zip(d['targets'],info['cells'],strict=True):
            amounts.add(t['amount'].lstrip('-'))
            if t['style'].startswith('stroke'):
                assert item['mark'] and not item['parts'][0]['text'].startswith('-')
            elif t['style'] in ('above','below'):
                sign,digits=item['parts']
                assert sign['text']=='-' and (sign['y']<digits['y'])==(t['style']=='above')
            elif t['style'].startswith('wrap'):
                first,last=item['parts']
                assert first['y']<last['y'] and first['text'][-1] in '.,'
            elif t['style']=='currency':
                assert item['literal'].startswith('-$')
    assert len(amounts)==108
    print('Verified 6 documents and 108 source cells.')


if __name__=='__main__':
    if not __debug__:
        raise ValueError('Enable assertions')
    verify(Path(sys.argv[1]) if len(sys.argv)>1 else Path('.'))
