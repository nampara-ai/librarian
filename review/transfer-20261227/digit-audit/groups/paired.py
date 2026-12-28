"""Targeted layout experiment after reading the grouped-table change."""
from pathlib import Path
import json
import hashlib
import fitz

ROWS = ['Hickory', 'Alder', 'Ash', 'Walnut', 'Beech', 'Pine', 'Oak', 'Cedar']


def prepare(left, right, base):
    doc = fitz.open()
    pg = doc.new_page(width=640, height=440)
    font = pg.insert_font(fontname='cour')
    headings = ['Requested', 'Released']
    n = left + right
    x0, start, end, y0, height = 35, 165, 595, 84, 23
    width = (end - start) / n
    cells = []

    def center(x, y, text):
        w = fitz.get_text_length(text, fontname='helv', fontsize=10)
        pg.insert_text((x-w/2, y), text, fontsize=10)

    for i in range(len(ROWS)+3):
        y = y0 + height*i
        pg.draw_line((x0, y), (end, y), width=.6)
    center(start + left*width/2, y0+15, headings[0])
    center(end - right*width/2, y0+15, headings[1])
    cols = ['East', 'West', 'North'][:left] + ['East', 'West', 'North'][:right]
    pg.insert_text((x0+7, y0+height+15), 'Site', fontsize=10)
    for j, name in enumerate(cols):
        center(start + width*(j+.5), y0+height+15, name)
    for i, name in enumerate(ROWS):
        y = y0+(2+i)*height+15
        pg.insert_text((x0+7, y), name, fontsize=10)
        row = [name]
        for j in range(n):
            value = '' if (i + j) % n == 1 else str(1100+73*i+249*j)
            row.append(value)
            if value:
                pg.insert_text((start+width*(j+1)-34, y), value, fontname='cour', fontsize=10)
        cells.append(row)
    ref = doc.get_new_xref()
    doc.update_object(ref, '<<>>')
    mapping = f"""/CIDInit /ProcSet findresource begin
12 dict begin begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /D def /CMapType 2 def
1 begincodespacerange <00> <FF> endcodespacerange
1 beginbfrange <30> <39> <{base:04x}> endbfrange
endcmap CMapName currentdict /CMap defineresource pop end end"""
    doc.update_stream(ref, mapping.encode())
    doc.xref_set_key(font, 'ToUnicode', f'{ref} 0 R')
    data = doc.tobytes(no_new_id=True)
    doc.close()
    with fitz.open(stream=data, filetype='pdf') as check:
        raster = hashlib.sha256(check[0].get_pixmap(dpi=144).samples).hexdigest()
        words = [t[4] for t in check[0].get_text('words')]
        for row in cells:
            for v in row[1:]:
                assert not v or ''.join(chr(base + int(c)) for c in v) in words
    return data, dict(headings=headings, spans=[left, right], labels=['Site', *cols],
                      rows=cells, raster=raster)


if __name__ == '__main__':
    root = Path('pdfs')
    root.mkdir()
    truth = {}
    for a, b in [(2, 2), (2, 3), (3, 2)]:
        for key, base in [('clean', 48), ('shift', 68)]:
            pdf, ref = prepare(a, b, base)
            name = f'g{a}{b}'
            if key == 'clean':
                truth[name] = ref
            assert truth[name] == ref
            (root/(name+'-'+key+'.pdf')).write_bytes(pdf)
    Path('truth.json').write_text(json.dumps(truth, indent=2)+'\n')
