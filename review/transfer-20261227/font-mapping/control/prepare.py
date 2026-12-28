"""Single-page natural PDF check. Run from a fresh scratch directory."""
import hashlib
import json
from pathlib import Path
import subprocess

import fitz

URL = 'https://www.novartis.com/de-de/sites/novartis_de/files/novartis-integrated-report-2024.pdf'
SHA = '7898ce336a3073f92d44a3ca36d9e1deefb6fcd0647ae4605e167aaa85e73285'
STEM = '58bc3deae17d'
# Visually transcribed from a 4x render clipped to (630, 230, 805, 505) points.
# Rows in reading order. Skip unprinted and nonnumeric values.
PRICES = [
    (159, '50317', '45440', '11', '12'),
    (209, '14544', '9769', '49', '55'),
    (258, '28.9', '21.5', None, None),
    (308, '11939', '8572', '39', '45'),
    (358, None, '6282', None, None),
    (408, '11939', '14854', None, None),
    (457, '5.92', '4.13', '43', '49'),
    (507, None, '3.02', None, None),
    (557, '5.92', '7.15', None, None),
    (607, '19494', '16372', '19', '22'),
    (657, '38.7', '36.0', None, None),
    (706, '15755', '13446', '17', '21'),
    (756, '7.81', '6.47', '21', '24'),
    (806, '16253', '13160', '24', None),
    (951, '88.70', '84.87', '5', None),
    (1001, '97.31', '100.97', '-4', None),
    (1051, '3.50', '3.30', '6', None),
]
COLUMNS = [(65,216,'2024'), (245,398,'2023'), (425,530,'change'),(598,691,'constant')]


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def prepare():
    p = Path('nov.pdf')
    if not p.is_file():
        raw = subprocess.check_output(['curl','--proto','=https','--proto-redir','=https',
                                       '-fsSL','--max-filesize','8000000','--max-time','60',URL])
        if sha(raw) != SHA:
            raise ValueError('Source drift')
        p.write_bytes(raw)
    assert sha(p.read_bytes()) == SHA
    cells = []
    for i, (y,*values) in enumerate(PRICES):
        for val,(left,right,col) in zip(values,COLUMNS,strict=True):
            if val is None:
                continue
            cells.append(dict(row=i+1,column=col,value=val,
                              box=[630+left/4,230+(y-21)/4,630+right/4,230+(y+21)/4]))
    pdfs = Path('pdfs')
    pdfs.mkdir()
    with fitz.open(p) as full, fitz.open() as sub:
        sub.insert_pdf(full,from_page=18,to_page=18)
        output = pdfs/(STEM+'.pdf')
        sub.save(output,no_new_id=True,deflate=True)
        with fitz.open(output) as rebuilt:
            a = full[18].get_pixmap(dpi=144,colorspace=fitz.csGRAY)
            b = rebuilt[0].get_pixmap(dpi=144,colorspace=fitz.csGRAY)
            assert a.samples == b.samples
            assert rebuilt[0].read_contents() == full[18].read_contents()
            xref = next(f[0] for f in rebuilt[0].get_fonts() if 'VoltaModernText-55Roman' in f[3])
            enc = int(rebuilt.xref_get_key(xref,'Encoding')[1].split()[0])
            assert '/eight.tab' in rebuilt.xref_object(enc)
            assert rebuilt.xref_get_key(xref,'ToUnicode')[0] == 'xref'
    inventory = dict(url=URL,source_sha256=SHA,page=19,stem=STEM,sha256=sha(output.read_bytes()),cells=cells)
    data = json.dumps(inventory,indent=2).encode()
    Path('truth.json').write_bytes(data)
    print(len(cells),sha(data),inventory['sha256'])


if __name__ == '__main__':
    prepare()
