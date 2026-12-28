"""Render and validate three paired public PDF groups in an empty scratch folder."""
import json
import re
import subprocess
from hashlib import sha256
from pathlib import Path

import fitz
from score import compare


def digest(raw):
    return sha256(raw).hexdigest()


INVENTORY = 'eb1dec723aa2c4c2b130f679cbb1bdd6aab1f60be5359b7df167c3d49a96f083'
CODES = dict(original='0123456789', partial='0128456739', full='9876543210')


def source(item):
    path = Path('inputs') / (item['id'] + '.pdf')
    if path.exists():
        data = path.read_bytes()
    else:
        data = subprocess.check_output([
            'curl', '-qfsSL', '--proto', '=https', '--proto-redir', '=https',
            '--max-time', '60', '--max-filesize', '4900000', item['url']
        ])
    if digest(data) != item['source_sha256']:
        raise ValueError('Unexpected source digest for ' + item['id'])
    if not path.exists():
        path.write_bytes(data)
    return fitz.open(stream=data, filetype='pdf')


def render(page):
    return digest(page.get_pixmap(dpi=144, colorspace=fitz.csRGB, alpha=False).samples)


def objects(page):
    maps = set()
    fonts = []
    for xref, ext, kind, name, *_ in page.get_fonts():
        tp, ref = page.parent.xref_get_key(xref, 'ToUnicode')
        assert tp == 'xref' and ext == 'ttf'
        key = int(ref.split()[0])
        maps.add(key)
        fonts.append((kind, name, digest(page.parent.extract_font(xref)[3]),
                      digest(page.parent.xref_stream(key))))
    return sorted(maps), sorted(fonts)


def alter(stream, table):
    # Only the explicit destinations of decimal digits ever change.
    n = 0

    def pairs(block):
        nonlocal n
        parts = re.findall(rb'(<[0-9a-fA-F]+>\s*<)([0-9a-fA-F]+)>', block[0])
        assert len(parts) * 2 == len(re.findall(rb'<[0-9a-fA-F]+>', block[0]))
        def single(m):
            nonlocal n
            original = int(m[2], 16)
            if 48 <= original < 58:
                changed = ord(table[original-48])
                n += changed != original
                return m[1] + b'%04X>' % changed
            return m[0]
        return re.sub(rb'(<[0-9a-fA-F]+>\s*<)([0-9a-fA-F]+)>', single, block[0])

    def ranges(m):
        nonlocal n
        # Two original Arial maps contain contiguous digits and punctuation.
        count = int(m[2], 16) - 0x13 + 1
        assert count in (11, 12)
        n += sum(a != b for a, b in zip(table, CODES['original']))
        text = table + ':;'[:count-10]
        return m[1] + b'[' + b''.join(b'<%04X>' % ord(ch) for ch in text) + b']'

    stream = re.sub(rb'beginbfchar\b.*?endbfchar', pairs, stream, flags=re.S)
    stream = re.sub(rb'(<0013>\s*<(001[deDE])>\s*)<0030>', ranges, stream)
    return stream, n


def corrupt(doc, keys, table):
    updates = {}
    for xref in keys:
        raw = doc.xref_stream(xref)
        edited, n = alter(raw, table)
        if n:
            doc.update_stream(xref, edited, compress=True)
            updates[xref] = dict(before=digest(raw), after=digest(edited), mapped=n)
    assert updates
    modified = doc.tobytes(garbage=0, no_new_id=True)
    with fitz.open(stream=modified, filetype='pdf') as saved:
        assert saved.xref_length() == doc.xref_length()
        for x in range(1, saved.xref_length()):
            if x in updates:
                assert digest(saved.xref_stream(x)) == updates[x]['after']
    return modified, updates


def verify_objects(base, edited, changed):
    assert base.xref_length() == edited.xref_length()
    for x in range(1, base.xref_length()):
        if x in changed:
            continue
        assert base.xref_object(x) == edited.xref_object(x)
        if base.xref_is_stream(x):
            assert base.xref_stream(x) == edited.xref_stream(x)


def verify_numbers(page, item, table):
    words = page.get_text('words')
    changed = 0
    for target in item['targets']:
        a,b,c,d = target['rect']
        parts = [(x,w) for x,y,u,v,w,*_ in words if a <= (x+u)/2 < c and b <= (y+v)/2 < d]
        observed = ''.join(w for _, w in sorted(parts))
        value = target['amount'].translate(str.maketrans(CODES['original'], table))
        assert compare(value, observed) == 'exact', (item['id'], value, observed)
        changed += value != target['amount']
    return changed


def prepare():
    raw = Path(__file__).with_name('sources.json').read_bytes()
    if digest(raw) != INVENTORY:
        raise ValueError('Changed visual references')
    docs = json.loads(raw)
    Path('inputs').mkdir(exist_ok=True)
    inventories = {kind: [] for kind in CODES}
    for group in CODES:
        Path(group).mkdir()
    evidence = []
    for item in docs:
        name = item['id']
        with source(item) as original, fitz.open() as sub:
            num = item['original_page'] - 1
            page = original[num]
            pixels = render(page)
            fonts = objects(page)[1]
            sub.insert_pdf(original, from_page=num, to_page=num)
            clean = sub.tobytes(garbage=1, no_new_id=True)
        with fitz.open(stream=clean, filetype='pdf') as control:
            keys, embedded = objects(control[0])
            assert embedded == fonts
            for group, table in CODES.items():
                with fitz.open(stream=clean, filetype='pdf') as work:
                    pdf, changes = (clean, {}) if group == 'original' else corrupt(work, keys, table)
                with fitz.open(stream=pdf, filetype='pdf') as variant:
                    verify_objects(control, variant, changes)
                    p = variant[0]
                    assert render(p) == pixels
                    changed = verify_numbers(p, item, table)
                    inventories[group].append(dict(item, kind=group, pages=1, sha256=digest(pdf),
                                                   width=p.rect.width, height=p.rect.height))
                    evidence.append(dict(id=name, kind=group, rgb_144=pixels, changes=changes,
                                         affected=changed, fields=len(item['targets'])))
                    print(name, group, changed, len(item['targets']), len(pdf))
                (Path(group) / (name + '.pdf')).write_bytes(pdf)
    for label, data in [*inventories.items(), ('proof', evidence)]:
        output = (json.dumps(data, indent=2)+'\n').encode()
        Path(label+'.json').write_bytes(output)
        print(label, digest(output))


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Run with assertions enabled')
    prepare()
