"""Recreate the locked external controls and ToUnicode-only faults, offline after one fetch."""

from pathlib import Path
import argparse
import hashlib
import json
import re
import subprocess

import fitz
import pypdfium2 as pdfium
from PIL import Image, ImageChops


HERE = Path(__file__).resolve().parent
TRUTH_DIGEST = 'ccba9f26b4f774dc6bb1a89888619700a3aaa5672a08cfc01b7bfde5fdffa7a4'
# L,M preserve the sequential destination representation of the two parentheses.
FAULT = str.maketrans({'(': 'L', ')': 'M', '-': 'V', '−': 'V', ',': '^', '.': '@'})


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
        if b'[' in pairs:
            # Array-form ranges in these reports are standalone range blocks.
            check(kind == b'range' and int(count) == 1, m[0])
            start = m[0].index(b'[')
            stop = m[0].index(b']', start)
            def replace_item(item):
                c = chr(int(item[1], 16))
                return item[0] if c.translate(FAULT) == c else b'<%04X>' % ord(c.translate(FAULT))
            return m[0][:start] + re.sub(rb'<([a-fA-F0-9]{4})>', replace_item, m[0][start:stop]) + m[0][stop:]
        pattern = (rb'(<[\da-fA-F]+>)\s*' +
                   (rb'(<[\da-fA-F]+>)\s*' if kind == b'range' else rb'()') +
                   rb'<([\da-fA-F]{4}(?:[\da-fA-F]{4})*)>')
        matches = list(re.finditer(pattern, pairs))
        check(len(matches) == int(count) and not re.sub(pattern, b'', pairs).strip(), m[0])
        changed = bytearray(m[0])
        for row in reversed(matches):
            first, last, dst = row.groups()
            n = int(last[1:-1], 16) - int(first[1:-1], 16) + 1 if last else 1
            if len(dst)>4:
                value=bytes.fromhex(dst.decode()).decode('utf-16-be')
                check(n==1 and value.translate(FAULT)==value,'unsupported changed multi-character map')
                continue
            a = int(dst, 16)
            orig = ''.join(chr(a+i) for i in range(n))
            new = orig.translate(FAULT)
            if orig == new:
                continue
            check(0 < n <= 256, row[0])
            offset = m.start(3) - m.start() + row.start(3)
            if all(ord(c) == ord(new[0])+i for i, c in enumerate(new)):
                changed[offset:offset+4] = b'%04X' % ord(new[0])
            else:
                # A sequential range can require an array to change selected destinations.
                destinations = b' '.join(b'<%04X>' % ord(c) for c in new)
                changed[offset-1:offset+5] = b'[' + destinations + b']'
        return bytes(changed)
    return re.sub(rb'(\d+)\s+beginbf(char|range)\b(.*?)endbf\2', block, stream, flags=re.S)


def winansi_cmap(ligatures=False):
    """Encode a simple WinAnsi font's defined destinations in one-byte source order."""
    entries = ["<1E> <FB02>", "<1F> <FB01>"] if ligatures else []
    for i in range(32, 256):
        try:
            char = bytes([i]).decode('cp1252')
        except UnicodeDecodeError:
            continue
        if i == 127:
            continue
        entries.append(f'<{i:02X}> <{ord(char):04X}>')
    lines = [
        '/CIDInit /ProcSet findresource begin', '12 dict begin', 'begincmap',
        '/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def',
        '/CMapName /Adobe-Identity-UCS def', '/CMapType 2 def',
        '1 begincodespacerange', '<00> <FF>', 'endcodespacerange']
    for i in range(0, len(entries), 90):
        chunk = entries[i:i+90]
        lines += [f'{len(chunk)} beginbfchar', *chunk, 'endbfchar']
    lines += ['endcmap', 'CMapName currentdict /CMap defineresource pop', 'end', 'end', '']
    return chr(10).join(lines).encode('ascii')


def damage_copy(original):
    changed, attached = [], []
    with fitz.open(stream=original, filetype='pdf') as doc:
        refs, simple = set(), {False: set(), True: set()}
        for xref, _, subtype, *_ in doc[0].get_fonts():
            key, value = doc.xref_get_key(xref, 'ToUnicode')
            if key == 'xref':
                refs.add(int(value.split()[0]))
            elif key == 'null' and subtype in ('TrueType','Type1'):
                enc, target = doc.xref_get_key(xref, 'Encoding')
                if (enc, target) == ('name', '/WinAnsiEncoding') or (enc=='null' and subtype=='TrueType'):
                    simple[False].add(xref)
                elif enc == 'xref':
                    obj = int(target.split()[0])
                    check(doc.xref_get_key(obj, 'BaseEncoding') == ('name', '/WinAnsiEncoding'), 'unsupported base')
                    check(re.sub(r'\s+', '', doc.xref_get_key(obj, 'Differences')[1]) == '[30/fl/fi]', 'unexpected Differences')
                    simple[True].add(xref)
        for ref in sorted(refs):
            before = doc.xref_stream(ref)
            after = damage(before)
            if after != before:
                doc.update_stream(ref, after)
                changed.append(ref)
        added = []
        for ligatures, fonts in simple.items():
            if not fonts:
                continue
            added.append(ligatures)
            ref = doc.get_new_xref()
            doc.update_object(ref, '<<>>')
            doc.update_stream(ref, damage(winansi_cmap(ligatures)))
            for x in sorted(fonts):
                doc.xref_set_key(x, 'ToUnicode', f'{ref} 0 R')
                attached.append(x)
        check(changed or attached, 'no mapping change')
        altered = doc.tobytes(no_new_id=True)
    with fitz.open(stream=original, filetype='pdf') as a, fitz.open(stream=altered, filetype='pdf') as b:
        check(a.xref_length()+len(added) == b.xref_length(), 'object count')
        for ref, ligatures in enumerate(added, a.xref_length()):
            check(b.xref_stream(ref) == damage(winansi_cmap(ligatures)), 'new WinAnsi ToUnicode stream')
            for obj in simple[ligatures]:
                a.xref_set_key(obj, 'ToUnicode', f'{ref} 0 R')
        for obj in range(1, a.xref_length()):
            if obj in changed:
                check(damage(a.xref_stream(obj)) == b.xref_stream(obj), ('CMap', obj))
            else:
                check(a.xref_object(obj) == b.xref_object(obj), ('object', obj))
                check(a.xref_stream_raw(obj) == b.xref_stream_raw(obj), ('stream', obj))
    return altered, changed, attached


def rgb(page):
    p = page.get_pixmap(dpi=144, colorspace=fitz.csRGB, alpha=False)
    return Image.frombytes('RGB', (p.width,p.height),p.samples)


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
                            chars.append(((box.x0 + box.x1) * .5, (box.y0 + box.y1) * .5, c['c']))
        chars.sort(key=lambda entry: entry[0])
        for target in targets:
            rect = fitz.Rect(target['rect'])
            observed = ''.join(c for x, y, c in chars
                               if rect.x0 <= x < rect.x1 and rect.y0 <= y < rect.y1).replace('−', '-')
            # Preserve raw text for labels with visible and embedded text differences.
            amount = target.get('raw_in_rect', target['amount'])
            expected = amount.translate(FAULT) if modified else amount
            check(expected == observed,
                  (target, observed, expected))
        return pixels(page)



def check_glyphs(data, targets, modified):
    """Verify each visible source and altered value with two additional glyph paths."""
    with fitz.open(stream=data, filetype='pdf') as doc:
        traces = [(ch[3], chr(ch[0])) for span in doc[0].get_texttrace()
                  if span['type'] != 3 and span['opacity'] > 0 for ch in span['chars']
                  if not chr(ch[0]).isspace()]
    with pdfium.PdfDocument(data) as doc:
        page = doc[0]
        left, _, _, top = page.get_bbox()
        text = page.get_textpage()
        direct = []
        for i in range(text.count_chars()):
            c = text.get_text_range(i, 1)
            if c.strip():
                x0, y0, x1, y1 = text.get_charbox(i)
                direct.append(((x0 - left, top - y1, x1 - left, top - y0), c))
    gaps = []
    for origin, chars in [('MuPDF trace', traces), ('PDFium', direct)]:
        for target in targets:
            l, t, r, b = target['rect']
            row = sorted((x0, x1, c) for (x0, y0, x1, y1), c in chars
                         if l <= (x0 + x1) / 2 < r and t <= (y0 + y1) / 2 < b)
            value = ''.join(c for _, _, c in row).replace('−', '-')
            label = target['amount']
            expected = label.translate(FAULT) if modified else label
            check(value == expected, (origin, target, value, expected))
            if origin == 'PDFium' and not modified and target['style'] == 'wide':
                check(value[0] == '-' and value[1].isdigit(), value)
                gap = row[1][0] - row[0][1]
                check(gap >= 12, ('detached sign gap', gap, target))
                gaps.append(round(gap, 2))
    return gaps


def make(case, root):
    fitz.TOOLS.set_icc(False)
    with fitz.open(stream=acquire(case, root), filetype='pdf') as src, fitz.open() as out:
        i = case['page'] - 1
        before = rgb(src[i])
        content = sha(src[i].read_contents())
        out.insert_pdf(src, from_page=i, to_page=i)
        original = out.tobytes(garbage=1, no_new_id=True)
    altered, refs, attached = damage_copy(original)
    gaps = check_glyphs(original, case['targets'], False)
    check_glyphs(altered, case['targets'], True)
    a = verify(original, case['targets'], False)
    b = verify(altered, case['targets'], True)
    with fitz.open(stream=original,filetype='pdf') as old, fitz.open(stream=altered,filetype='pdf') as changed:
        check(old[0].get_text().translate(FAULT) == changed[0].get_text(),'unexpected source encoding change')
    check(a == b, 'MuPDF pair RGB mismatch')
    with fitz.open(stream=original, filetype='pdf') as base:
        check(sha(base[0].read_contents()) == content, 'page content changed')
        delta = max(i for _,i in ImageChops.difference(before, rgb(base[0])).getextrema())
        check(delta <= 4, 'source isolation RGB mismatch')
    fitz.TOOLS.set_icc(True)
    with fitz.open(stream=original, filetype='pdf') as base, fitz.open(stream=altered, filetype='pdf') as fault:
        managed = pixels(base[0])
        check(managed == pixels(fault[0]), 'MuPDF color-managed pair mismatch')
    p = poppler(original)
    check(p == poppler(altered), 'Poppler RGB mismatch')
    for variant, data in [('original', original), ('altered', altered)]:
        (root / variant / (case['id']+'.pdf')).write_bytes(data)
    return dict(id=case['id'], original_sha256=sha(original), altered_sha256=sha(altered),
                changed_ToUnicode_xrefs=refs, added_ToUnicode_to_WinAnsi_fonts=attached,
                verified_complete_pairs=len(case['targets']),
                min_wide_gap_pt=min(gaps), max_wide_gap_pt=max(gaps),
                changed_labels=sum(t['amount'] != t['amount'].translate(FAULT)
                                   for t in case['targets']),
                source_rgb144_sha256=sha(before.tobytes()), max_isolation_delta=delta,
                content_sha256=content, mupdf_noicc_pair_rgb144_sha256=a,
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
                 pypdfium2=str(pdfium.PYPDFIUM_INFO), pdfium=str(pdfium.PDFIUM_INFO),
                 poppler=poppler_v.stderr.splitlines()[0], cases=[])
    for case in json.loads(truth):
        print(case['id'], flush=True)
        proof['cases'].append(make(case, root))
    (root / 'proof.json').write_text(json.dumps(proof, indent=2)+'\n')


if __name__ == '__main__':
    main()
