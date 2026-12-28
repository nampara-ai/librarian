"""Generate standalone PDF pairs. The numeric rows are fixed before the headings."""
import hashlib
import json
from pathlib import Path
import random
import sys

import fitz
import pypdfium2 as pd
import pypdfium2.raw as raw


def digest(data):
    return hashlib.sha256(data).hexdigest()


def require(ok, context):
    if not ok:
        raise ValueError(context)


# Body face, type size, rail spacing, upper/lower baseline gap in em,
# witness placement, paired left/right mark roles, variation.
# D means an independent dash, S means a signed amount, U is unassigned.
CASES = [
    ('cour', 12, 62, 2.85, 'below', 'DD', 'SS', 'same_header'),
    ('tibo', 13, 84, 7.25, 'below', 'SS', 'DD', 'same_header'),
    ('heit', 12, 64, 3.15, 'above', 'DD', 'SS', 'reverse'),
    ('cobo', 11, 78, 5.40, 'above', 'SS', 'DD', 'reverse'),
    ('tibi', 14, 74, 3.25, 'below', 'DD', 'SS', 'no_repeat'),
    ('cour', 13, 70, 5.75, 'below', 'SS', 'DD', 'no_repeat'),
    ('tibo', 11, 66, 3.60, 'below', 'DS', 'SS', 'one_left'),
    ('heit', 13, 72, 3.60, 'below', 'SS', 'SD', 'one_right'),
    ('cobo', 12, 71, 0, 'none', 'DD', 'SS', 'no_counterpart'),
    ('tibo', 12, 59, 0, 'none', 'SS', 'DD', 'legend_only'),
    ('cour', 12, 71, 0, 'none', 'UU', None, 'unheaded'),
    ('tibo', 12, 64, 6.40, 'below', 'UU', None, 'unheaded'),
]
HEADERS = ('East', 'Central', 'West', 'Coast')
LEFT = ('North', 'South', 'Inland', 'Harbor')


def schedules(n, variant):
    rng = random.Random(7361 + n)
    nums = iter(str(v) for v in rng.sample(range(10101, 99899), 18))
    small = iter(str(v) for v in rng.sample(range(1001, 9999), 8))
    top = [[mark, next(nums), mark, next(nums)] for mark in ('', '-', '', '', '-', '')]
    side = [[next(small), '', next(small), ''] for _ in range(3)]
    if variant == 'one_left':
        for row in side:
            row[2] = ''
    if variant == 'one_right':
        for row in side:
            row[0] = ''
    return top, side


def build(n, config, role, name):
    font, fs, pitch, gap, place, _, _, variant = config
    w, h = 208 + pitch * 3, 470
    doc = fitz.open()
    page = doc.new_page(width=w, height=h)
    xs = [167 + i * pitch for i in range(4)]
    positions = []
    dashes = []
    rows = []

    def put(x, y, s, face='helv', size=9, align='right'):
        width = fitz.get_text_length(s, fontname=face, fontsize=size)
        origin = x - width if align == 'right' else x
        require(origin > 4 and origin + width < w - 4 and y < h - 9, (name, x, y, s))
        page.insert_text((origin, y), s, fontname=face, fontsize=size)
        return (round(origin - 1.8, 3), round(y - size, 3), round(origin + width + 1.8, 3), round(y + size * .27, 3))

    def caption(y, txt, heads):
        put(24, y, txt, 'hebo', 9, 'left')
        for x, text in zip(xs, heads):
            if text:
                put(x, y, text, 'hebo', 9)

    def one(y, line, items, main):
        rows.append([round(y, 3), items])
        put(24, y, line, 'helv', 9, 'left')
        boxes = [put(x, y, val, font, fs) if val else None for x, val in zip(xs, items)]
        for k, val in enumerate(items):
            if val == '-':
                if role[k // 2] == 'D':
                    dashes.append(dict(row=line, column=k, box=boxes[k]))
            elif val:
                mark = role[k // 2] if k in (1, 3) and items[k - 1] == '-' else None
                kind = {'D': 'positive', 'S': 'negative', 'U': 'ambiguous'}.get(mark, 'ordinary' if main else 'witness')
                positions.append(dict(row=line, column=k, kind=kind, digits=val, box=boxes[k],
                                      mark_box=boxes[k - 1] if mark else None))

    main, support = schedules(n, variant)
    if variant == 'legend_only':
        note = ('Dashes occupy empty fields in the first and third columns. All figures are positive.'
                if role == 'DD' else 'Two signed values per row. A leading dash indicates a decline.')
    elif role == 'UU':
        note = 'Partial extract. Column headings and legend unavailable.'
    elif role == 'DD':
        note = 'The regional schedule has four fields. Dashes mean unavailable. All figures are positive.'
    elif role == 'SS':
        note = 'Two regional net changes. A leading minus indicates a decline.'
    else:
        note = ('East and Central are positive. Dashes there mean unavailable. Coast shows signed change.'
                if role == 'DS' else
                'West and Coast are positive. Dashes there mean unavailable. Central shows signed change.')
    put(24, 28, 'Warehouse returns', 'hebo', 14, 'left')
    put(24, 44, note, 'helv', 7.5, 'left')

    heads = [s if c % 2 or role[c // 2] == 'D' else '' for c, s in enumerate(HEADERS)]
    ay = by = 84.
    step = fs * 1.69
    if place == 'above':
        ay = by + step * (len(support) - 1) + gap * fs
    elif place == 'below':
        by = ay + step * (len(main) - 1) + gap * fs
    if variant == 'legend_only':
        heads = []
    label_a = 'Regions'
    label_b = 'Regions' if 'D' in role else 'Stock'
    other = heads if 'D' in role else LEFT
    order = ['support', 'main'] if place == 'above' else ['main', 'support']
    for group in order:
        if group == 'support' and place == 'none':
            continue
        is_main = group == 'main'
        start = ay if is_main else by
        if role != 'UU':
            if variant == 'no_repeat' and not is_main:
                caption(start - 1.2 * fs, 'Regions continued' if role == 'DD' else 'Stock on hand', [])
            else:
                caption(start - 1.2 * fs, label_a if is_main else label_b, heads if is_main else other)
            if variant in ('reverse', 'no_repeat') and start > 84.:
                yline = start - 2.29 * fs
                page.draw_line((23, yline), (xs[-1] + 5, yline), color=(0.4, 0.4, 0.4), width=0.7)
        labels = ('Iron', 'Zinc', 'Brass', 'Steel', 'Nickel', 'Tin') if is_main else ('Cotton', 'Hemp', 'Silk')
        for i, (line, values) in enumerate(zip(labels, main if is_main else support, strict=True)):
            one(start + i * step, line, values, is_main)

    pdf = doc.tobytes(no_new_id=True)
    doc.close()
    with pd.PdfDocument(pdf) as view:
        p = view[0]
        text = p.get_textpage()
        glyphs = []
        for idx in range(text.count_chars()):
            ch = chr(raw.FPDFText_GetUnicode(text, idx))
            if ch.isspace() or raw.FPDFText_IsGenerated(text, idx):
                continue
            l, b, r, t = text.get_charbox(idx)
            glyphs.append((idx, ch, (l + r) / 2, h - (t + b) / 2))

        def at(box, value):
            l, t, r, b = box
            got = [(i, c) for i, c, x, y in glyphs if l <= x < r and t <= y < b]
            require(''.join(c for _, c in got) == value, (name, got, box, value))
            return [i for i, _ in got]

        used = set()
        for cell in positions:
            ids = cell['body'] = at(cell['box'], cell['digits'])
            if cell['mark_box']:
                cell['mark'] = at(cell['mark_box'], '-')[0]
                ids = ids + [cell['mark']]
            require(used.isdisjoint(ids), (name, 'overlap'))
            used.update(ids)
        for control in dashes:
            control['index'] = at(control['box'], '-')[0]
        require(used == {i for i, c, x, y in glyphs if c in '0123456789-' and y > 60}, (name, 'unmarked'))
        # Compare only stripes containing the data rows, excluding labels and headers.
        image = p.render(scale=3, grayscale=True).to_pil()
        stripes = b''.join(image.crop((0, int((y - fs * .90) * 3), image.width, int((y + fs * .25) * 3))).tobytes() for y, _ in rows)
        page_hash = digest(image.tobytes())
    return pdf, dict(id=name, pair=n, variant=variant, font=font, size=fs, pitch=pitch,
                     gap_em=gap, place=place, role=role, fields=positions, placeholders=dashes,
                     sha256=digest(pdf), raster=page_hash, data_rows=digest(stripes))


def generate(out):
    out.mkdir(parents=True, exist_ok=False)
    (out / 'pdfs').mkdir()
    truth = []
    for i, config in enumerate(CASES, 1):
        prior = None
        for role, suffix in zip(config[5:7], 'ab', strict=True):
            if role:
                key = f'p{i:02d}{suffix}'
                pdf, entry = build(i, config, role, key)
                if prior:
                    require(prior['data_rows'] == entry['data_rows'], (key, 'visible rows diverge'))
                prior = entry
                truth.append(entry)
                (out / 'pdfs' / (key + '.pdf')).write_bytes(pdf)
    encoded = (json.dumps(item, sort_keys=True, separators=(',', ':')) for item in truth)
    (out / 'truth.json').write_text('[\n' + ',\n'.join(encoded) + '\n]\n')


if __name__ == '__main__':
    generate(Path(sys.argv[1]))
