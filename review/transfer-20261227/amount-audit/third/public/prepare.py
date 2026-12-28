"""Recreate the locked external controls and ToUnicode-only faults, offline after one fetch."""

from pathlib import Path
import argparse
import hashlib
import json
import re
import subprocess

import fitz


HERE = Path(__file__).resolve().parent
TRUTH_DIGEST = '436e1c3900f18774d0fb06a1ce3e24b1c52f2cd1be6509d43a79e8e0d86d8771'
# U,V preserve the sequential destination representation of the two parentheses.
FAULT = str.maketrans({'(': 'U', ')': 'V', '-': 'Q', '−': 'Q', ',': '/', '.': '*'})


def sha(data):
    return hashlib.sha256(data).hexdigest()


def check(ok, details):
    if not ok:
        raise ValueError(details)


def acquire(case, root):
    f = root / 'cache' / (case['id'] + '.pdf')
    data = f.read_bytes() if f.exists() else subprocess.check_output([
        'curl', '-qfsSL', '--proto', '=https', '--proto-redir', '=https',
        '--max-time', '60', '--max-filesize', '4800000', case['url']])
    check(sha(data) == case['source_sha256'], f'{f} hash mismatch')
    if not f.exists():
        f.write_bytes(data)
    return data


def damage(stream):
    """Fail closed on CMap syntax outside the fixed sources' BMP mappings."""
    def block(m):
        count, kind, pairs = m.groups()
        pattern = (rb'(<[\da-fA-F]+>)\s*' +
                   (rb'(<[\da-fA-F]+>)\s*' if kind == b'range' else rb'()') +
                   rb'<([\da-fA-F]{4})>')
        matches = list(re.finditer(pattern, pairs))
        check(len(matches) == int(count) and not re.sub(pattern, b'', pairs).strip(), m[0])
        changed = bytearray(m[0])
        for row in matches:
            first, last, dst = row.groups()
            n = int(last[1:-1], 16) - int(first[1:-1], 16) + 1 if last else 1
            a = int(dst, 16)
            orig = ''.join(chr(a+i) for i in range(n))
            new = orig.translate(FAULT)
            if orig == new:
                continue
            check(n > 0 and all(ord(c) == ord(new[0])+i for i, c in enumerate(new)), row[0])
            offset = m.start(3) - m.start() + row.start(3)
            changed[offset:offset+4] = b'%04X' % ord(new[0])
        return bytes(changed)
    return re.sub(rb'(\d+)\s+beginbf(char|range)\b(.*?)endbf\2', block, stream, flags=re.S)


def damage_copy(original):
    changed = []
    with fitz.open(stream=original, filetype='pdf') as doc:
        refs = set()
        for xref, *_ in doc[0].get_fonts():
            key, value = doc.xref_get_key(xref, 'ToUnicode')
            if key == 'xref':
                refs.add(int(value.split()[0]))
        for ref in sorted(refs):
            before = doc.xref_stream(ref)
            after = damage(before)
            if after != before:
                doc.update_stream(ref, after)
                changed.append(ref)
        check(changed, 'no ToUnicode destinations changed')
        altered = doc.tobytes(no_new_id=True)
    with fitz.open(stream=original, filetype='pdf') as a, fitz.open(stream=altered, filetype='pdf') as b:
        check(a.xref_length() == b.xref_length(), 'object count')
        for obj in range(1, a.xref_length()):
            if obj in changed:
                check(damage(a.xref_stream(obj)) == b.xref_stream(obj), ('CMap', obj))
            else:
                check(a.xref_object(obj) == b.xref_object(obj), ('object', obj))
                check(a.xref_stream_raw(obj) == b.xref_stream_raw(obj), ('stream', obj))
    return altered, changed


def pixels(page):
    return sha(page.get_pixmap(dpi=144, colorspace=fitz.csRGB, alpha=False).samples)


def poppler(data):
    ppm = subprocess.check_output(['pdftoppm', '-r', '144', '-singlefile', '-'], input=data)
    check(ppm.startswith(b'P6') and len(ppm) > 1000000, 'invalid poppler output')
    return sha(ppm)


def verify(data, targets, modified):
    with fitz.open(stream=data, filetype='pdf') as doc:
        page = doc[0]
        chars = []
        for block in page.get_text('rawdict', flags=0)['blocks']:
            for line in block.get('lines', []):
                for span in line['spans']:
                    for c in span['chars']:
                        box = fitz.Rect(c['bbox'])
                        if not c['c'].isspace():
                            chars.append(((box.tl + box.br) / 2, c['c']))
        for target in targets:
            rect = fitz.Rect(target['rect'])
            observed = ''.join(c for center, c in sorted(chars, key=lambda v: v[0].x)
                               if center in rect).replace('−', '-')
            amount = target['amount']
            expected = amount.translate(FAULT) if modified else amount
            check(expected == observed and (not modified or observed != amount),
                  (target, observed, expected))
        return pixels(page)


def make(case, root):
    fitz.TOOLS.set_icc(False)
    with fitz.open(stream=acquire(case, root), filetype='pdf') as src, fitz.open() as out:
        i = case['page'] - 1
        before = pixels(src[i])
        out.insert_pdf(src, from_page=i, to_page=i)
        original = out.tobytes(garbage=1, no_new_id=True)
    altered, refs = damage_copy(original)
    a = verify(original, case['targets'], False)
    b = verify(altered, case['targets'], True)
    check(before == a == b, 'MuPDF RGB mismatch')
    fitz.TOOLS.set_icc(True)
    with fitz.open(stream=original, filetype='pdf') as base, fitz.open(stream=altered, filetype='pdf') as fault:
        managed = pixels(base[0])
        check(managed == pixels(fault[0]), 'MuPDF color-managed pair mismatch')
    p = poppler(original)
    check(p == poppler(altered), 'Poppler RGB mismatch')
    for variant, data in [('original', original), ('altered', altered)]:
        (root / variant / (case['id']+'.pdf')).write_bytes(data)
    return dict(id=case['id'], original_sha256=sha(original), altered_sha256=sha(altered),
                changed_ToUnicode_xrefs=refs, verified_complete_pairs=len(case['targets']),
                mupdf_noicc_source_and_pair_rgb144_sha256=a,
                mupdf_managed_pair_rgb144_sha256=managed, poppler_pair_ppm144_sha256=p)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output_dir', type=Path)
    root = parser.parse_args().output_dir
    for folder in ['cache', 'original', 'altered']:
        (root / folder).mkdir(parents=True, exist_ok=True)
    truth = (HERE / 'truth.json').read_bytes()
    check(sha(truth) == TRUTH_DIGEST, 'truth hash mismatch')
    poppler_v = subprocess.run(['pdftoppm', '-v'], text=True, capture_output=True, check=True)
    proof = dict(truth_sha256=sha(truth), pymupdf=fitz.VersionBind,
                 poppler=poppler_v.stderr.splitlines()[0], cases=[])
    for case in json.loads(truth):
        print(case['id'], flush=True)
        proof['cases'].append(make(case, root))
    (root / 'proof-color.json').write_text(json.dumps(proof, indent=2)+'\n')
    # Preserve the original treatment digest and field names for the paired comparison.
    for case in proof['cases']:
        case.pop('mupdf_noicc_source_and_pair_rgb144_sha256')
        case['mupdf_source_and_pair_rgb144_sha256'] = case.pop('mupdf_managed_pair_rgb144_sha256')
        case['poppler_pair_ppm144_sha256'] = case.pop('poppler_pair_ppm144_sha256')
    (root / 'proof.json').write_text(json.dumps(proof, indent=2)+'\n')


if __name__ == '__main__':
    main()
