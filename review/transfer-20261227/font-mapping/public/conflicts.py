"""Build a controlled wrong-but-valid digit map test in private scratch storage.

Run python3 conflicts.py with single.json, evidence.json and single/*.pdf
in the scratch directory. Use 'single' for scoring the untouched controls.
"""
import re, hashlib, json
from pathlib import Path
import fitz

BASE=Path.cwd()
def digest(b):
    return hashlib.sha256(b).hexdigest()

def pixels(doc):
    page=doc[0]
    return digest(page.get_pixmap(matrix=fitz.Matrix(2,2),alpha=False).samples)

def generate():
    controls=json.loads((BASE/'single.json').read_text())
    proof={e['id']:e for e in json.loads((BASE/'evidence.json').read_text())}
    out=BASE/'conflict'
    out.mkdir(exist_ok=True)
    labels, audit=[], []
    for d in controls:
        if d['kind']!='named_variant':
            continue
        stem=d['id']
        direct=(BASE/'single'/(stem+'.pdf')).read_bytes()
        assert digest(direct)==d['sha256']
        doc=fitz.open(stream=direct,filetype='pdf')
        changes={}
        expected_hash=proof[stem]['orig_rgb_144dpi_sha256']
        assert pixels(doc)==expected_hash
        for font,meta in proof[stem]['removed'].items():
            key,ref=doc.xref_get_key(int(font),'ToUnicode')
            assert key=='xref'
            obj=int(ref.split()[0])
            before=doc.xref_stream(obj)
            assert digest(before)==meta['ToUnicode']
            assert b'beginbfrange' not in before
            matcher=rb'(?m)^(<[0-9a-fA-F]+>\s+<003)([0-9])>(?=\s*$)'
            after,n=re.subn(matcher,lambda m:m[1]+str((int(m[2])+1)%10).encode()+b'>',before)
            assert n>=10 and len(after)==len(before)
            assert len({m[2] for m in re.finditer(matcher,before)})==10
            assert sum(a!=b for a,b in zip(before,after))==n
            doc.update_stream(obj,after,compress=True)
            changes[obj]=dict(font=font,before=digest(before),after=digest(after),changed=n)
        data=doc.tobytes(garbage=0,no_new_id=True)
        modified=fitz.open(stream=data,filetype='pdf')
        source=fitz.open(stream=direct,filetype='pdf')
        assert pixels(modified)==expected_hash
        assert source.xref_length()==modified.xref_length()
        for obj in range(1,modified.xref_length()):
            if obj in changes:
                assert digest(modified.xref_stream(obj))==changes[obj]['after']
            else:
                assert source.xref_object(obj)==modified.xref_object(obj)
                if source.xref_is_stream(obj):
                    assert digest(source.xref_stream(obj))==digest(modified.xref_stream(obj))
        variant='c'+stem[1:]
        (out/(variant+'.pdf')).write_bytes(data)
        labels.append(dict(d,id=variant,source=stem,sha256=digest(data),kind='controlled_wrong_digit'))
        audit.append(dict(id=variant,orig_sha256=digest(direct),sha256=digest(data),
                          RGB_144dpi_sha256=expected_hash,changes=changes))
        print(variant,len(d['targets']),sum(z['changed'] for z in changes.values()),flush=True)
    for path,values in [('conflict.json',labels),('conflict-proof.json',audit)]:
        raw=(json.dumps(values,indent=2,ensure_ascii=False)+'\n').encode()
        (BASE/path).write_bytes(raw)
        print(path,digest(raw))
if __name__=='__main__':
    generate()
