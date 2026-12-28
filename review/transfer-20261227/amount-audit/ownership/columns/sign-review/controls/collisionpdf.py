# The controlled fault changes one Unicode destination. The ink is identical.
CMAP = """/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Adobe-Identity-UCS def
/CMapType 2 def
1 begincodespacerange
<00> <FF>
endcodespacerange
2 beginbfchar
<31> <0037>
<37> <0037>
endbfchar
endcmap
CMapName currentdict /CMap defineresource pop
end end
"""


def make_pdf(fonts, content, cmap=''):
    objects = [
        '<</Type/Catalog/Pages 2 0 R>>',
        '<</Type/Pages/Kids[3 0 R]/Count 1>>',
        f'<</Type/Page/Parent 2 0 R/MediaBox[0 0 120 270]/Resources<</Font<<{fonts}>>>>/Contents 4 0 R>>',
    ]
    for stream in (content, cmap):
        if stream:
            objects.append(f'<</Length {len(stream)}>>\nstream\n{stream}endstream')
    refs = f'xref\n0 {len(objects)+1}\n0000000000 65535 f \n'
    data = '%PDF-1.4\n'
    for i, body in enumerate(objects, 1):
        refs += f'{len(data):010} 00000 n \n'
        data += f'{i} 0 obj\n{body}\nendobj\n'
    data += f'{refs}trailer\n<</Size {len(objects)+1}/Root 1 0 R>>\nstartxref\n{len(data)}\n%%EOF'
    return data.encode('ascii')


def fixture(n, split, damaged, tilt):
    # The split case gives the genuine seven its own intact Helvetica dictionary.
    cmap = CMAP if damaged else CMAP.replace('<31> <0037>', '<31> <0031>')
    fonts = '/F0 <</Type/Font/Subtype/Type1/BaseFont/Helvetica/ToUnicode 5 0 R>>'
    if split:
        fonts += '/F1 <</Type/Font/Subtype/Type1/BaseFont/Helvetica>>'
    text = ''.join(f'BT /F0 14 Tf 8 {i*22+8} Td (1) Tj ET\n' for i in range(n))
    transform = '1 0.0000001 -0.0000001 1' if tilt else '1 0 0 1'
    text += f'BT /F{int(split)} 14 Tf {transform} 8 220 Tm (7) Tj ET\n'
    return make_pdf(fonts, text, cmap)
