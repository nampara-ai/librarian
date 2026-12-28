"""Paired native digit challenge on the new issuer screens."""
import ctypes as c
import math
import json
import os
import subprocess
import sys
from collections import Counter
from pathlib import Path

import fitz

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root / 'public'))
import prepare as p

p.FAULT = str.maketrans('17', '71')

# Leave WinAnsi characters outside 1 and 7 to the original PDFium fallback.
def sparse(ligatures=False):
    lines = p.winansi_cmap_original(ligatures).splitlines()
    k = lines.index(b'endcodespacerange') + 1
    return b'\n'.join(lines[:k] + [b'2 beginbfchar', b'<31> <0031>', b'<37> <0037>',
                                 b'endbfchar'] + lines[lines.index(b'endcmap'):] + [b''])


p.winansi_cmap_original = p.winansi_cmap
p.winansi_cmap = sparse
out = Path(sys.argv[2]).resolve()
out.mkdir(parents=True, exist_ok=True)
pdfium = os.environ['PDFIUM']
lib = c.CDLL(pdfium)
lib.FPDF_InitLibrary()
ptr = c.c_void_p
lib.FPDF_LoadDocument.restype = ptr
lib.FPDF_LoadPage.restype = ptr
lib.FPDFText_LoadPage.restype = ptr
lib.FPDFText_GetUnicode.restype = c.c_uint
lib.FPDFText_GetCharAngle.restype = c.c_float


def read(path):
    doc = ptr(lib.FPDF_LoadDocument(bytes(path), None))
    assert doc and lib.FPDF_GetPageCount(doc) == 1
    page = ptr(lib.FPDF_LoadPage(doc, 0))
    assert page
    text = ptr(lib.FPDFText_LoadPage(page))
    assert text
    n = lib.FPDFText_CountChars(text)
    data = ''.join(chr(lib.FPDFText_GetUnicode(text, i)) for i in range(n))
    near = [i for i, ch in enumerate(data) if ch in '17' and
            abs(math.degrees(lib.FPDFText_GetCharAngle(text, i)) - 360) < 1]
    lib.FPDFText_ClosePage(text)
    lib.FPDF_ClosePage(page)
    lib.FPDF_CloseDocument(doc)
    return data, near


def prepare(file, digest):
    key = file.stem
    original = file.read_bytes()
    assert p.sha(original) == digest
    altered, changed, attached = p.damage_copy(original)
    dest = out / file.name
    dest.write_bytes(altered)
    with fitz.open(file) as a, fitz.open(dest) as b:
        pixels = p.pixels(a[0])
        assert pixels == p.pixels(b[0])
        fonts = Counter(s['font'] for s in a[0].get_texttrace() for ch in s['chars']
                        if ch[0] in (49, 55))
    (before, near), (after, verify) = read(file), read(dest)
    assert near == verify
    assert len(before) == len(after)
    differences = [(i, x, y) for i, (x, y) in enumerate(zip(before, after)) if x != y]
    assert all(x + y in ('17', '71') for i, x, y in differences)
    assert len(differences) == before.count('1') + before.count('7') == sum(fonts.values())
    targets = {d: [i for i, x, y in differences if x == d] for d in '17'}
    assert sum(map(len, targets.values())) > 0
    print(key, len(differences), before.count('1') + before.count('7'), flush=True)
    return dict(near=near, original_sha256=digest, altered_sha256=p.sha(altered), rgb144=pixels,
                changed_maps=changed, attached_fonts=attached, visible_fonts=fonts,
                original_17=before.count('1') + before.count('7'), original_by_index=targets)


def save(name, data):
    (out / name).write_text(json.dumps(data, sort_keys=True, separators=(',', ':')) + '\n')


selection = json.loads(Path(__file__).with_name('selection.json').read_text())
(out / 'original').mkdir(exist_ok=True)
files = {}
truth = {}
for tag, item in selection.items():
    raw = (Path(sys.argv[3]) / (tag + '.pdf')).read_bytes()
    assert p.sha(raw) == item['sha']
    with fitz.open(stream=raw, filetype='pdf') as src:
        for number, count in item['hits']:
            key = tag + '-' + str(number)
            file = out / 'original' / (key + '.pdf')
            with fitz.open(stream=raw, filetype="pdf") as single:
                single.select([number - 1])
                file.write_bytes(single.tobytes(garbage=1, deflate=True, no_new_id=True))
            digest = p.sha(file.read_bytes())
            with fitz.open(file) as page:
                assert p.pixels(page[0]) == p.pixels(src[number - 1])
            files[key] = (file, digest)
            truth[key] = prepare(file, digest)
            assert len(truth[key]['near']) == count
save('truth.json', dict(pdfium=p.sha(Path(pdfium).read_bytes()), pymupdf=fitz.VersionBind, pages=truth))


def score(binary):
    rows = {}
    for k, (file, _) in files.items():
        targets = truth[k]['original_by_index']
        expected = {i: d for d in '17' for i in targets[d]}
        row = {}
        for condition, pdf in [('control', file), ('swapped', out / file.name)]:
            args = [binary, str(pdf)]
            if os.environ.get('LIB'):
                args = [binary, '--library', os.environ['LIB'], 'audit-digits',
                        str(pdf), '--pdfium', pdfium]
            result = json.loads(subprocess.check_output(args))
            assert len(result['pages']) == 1 and not result['pages'][0]['skipped']
            row[condition + "_coverage"] = result["pages"][0]
            readings = {f['index']: f for f in result['findings']}
            assert len(readings) == result['pages'][0]['flagged'] == len(result['findings'])
            if condition == 'control':
                row['control_flags'] = [[i, f['original'], f['proposed']] for i, f in readings.items()]
                continue
            hits = Counter()
            wrong = []
            outside = []
            for i, r in readings.items():
                if i not in expected:
                    outside.append(i)
                    continue
                assert r['original'] == expected[i].translate(p.FAULT)
                if r['proposed'] == expected[i]:
                    hits[expected[i]] += 1
                else:
                    wrong.append((i, r['proposed']))
            row['printed'] = {d: dict(count=len(targets[d]), exact=hits[d]) for d in '17'}
            row['near_exact'] = sum(i in readings and readings[i]['proposed'] == expected[i]
                                    for i in truth[k]['near'])
            row.update(wrong=wrong, outside=outside,
                       missing=sorted(set(expected) - set(readings)))
        rows[k] = row
        print(k, row['printed'], row['control_flags'], len(wrong), len(outside), flush=True)
    return rows


for name in sys.argv[4:]:
    label, binary = name.split('=', 1)
    report = score(binary)
    save(label + '.json', report)
