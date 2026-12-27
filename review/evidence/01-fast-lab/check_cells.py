"""For changed development pages, compare every cell, including blank ones."""
from pathlib import Path
import sys,json,fitz,pypdfium2 as pdfium
from lxml import html
from repair import choose

def norm(s):return ' '.join((s or '').split())

def audit(folder,results):
    for r in results:
        if r['native']==r['candidate']:continue
        name=r['id']
        assert int(name)%2
        pdf=folder/'pdfs'/(name+'.pdf')
        doc=fitz.open(pdf)
        page=doc[0]
        f=pdfium.PdfDocument(str(pdf))
        p=f[0]
        pred,_=choose(page.find_tables().tables,page.get_text('words'),p)
        p.close()
        f.close()
        doc.close()
        md=(folder/'ground-truth'/'markdown'/(name+'.md')).read_text(encoding='utf8')
        gold=html.fragment_fromstring(md,create_parent=True).xpath('.//table')
        assert len(gold)==len(pred)
        for j,(t,(act,grid)) in enumerate(zip(gold,pred)):
            assert not t.xpath('.//*[@rowspan>1 or @colspan>1]'), 'Compare only rectangular, unspanned tables'
            reference=[[norm(cell.text_content()) for cell in row.xpath('./td|./th')] for row in t.xpath('.//tr')]
            assert [len(row) for row in reference]==[len(row) for row in grid]
            mismatches=[(i,k) for i,row in enumerate(reference) for k,val in enumerate(row) if val!=norm(grid[i][k])]
            size=sum(map(len,grid))
            blank=sum(not v for row in reference for v in row)
            print(name,j+1,act,'matching cells',size-len(mismatches),'of',size,'blank references',blank,'differences',mismatches)
if __name__=='__main__':audit(Path(sys.argv[1]),json.loads(Path(sys.argv[2]).read_text()))
