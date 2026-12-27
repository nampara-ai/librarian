"""Integration check on a temporary native PDF with clickable links and visible URLs."""
from pathlib import Path
import tempfile,fitz,subprocess,json,os,sys
binary=Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as d:
 root=Path(d);source=root/'links.pdf'
 url='https://example.org/hidden/receipt?ref=178'
 printed='https://example.org/printed'
 with fitz.open() as doc:
  p=doc.new_page()
  p.insert_text((60,80),'Customer reference for invoice payment',fontsize=18)
  for row,line in enumerate(['See account history for the most recent payment.',printed,'All orders require a written confirmation from the purchasing agent.','Change requests are accepted until the shipping deadline.']):
   p.insert_text((60,130+25*row),line)
  for text,uri in [('account history',url),(printed,printed)]:
   p.insert_link(dict(kind=fitz.LINK_URI,from_=p.search_for(text)[0],uri=uri)|{'from':p.search_for(text)[0]})
  doc.save(source)
 doc={}
 for target,options in [('rich',[]),('labels',['--link-labels']),('plain',['--plain']),('both',['--plain','--link-labels'])]:
  out=root/target
  subprocess.run([binary,'--library',root/'empty','parse',source,'--pdfium',os.environ['PDFIUM'],'--words','--json','--create-output','-o',out,*options],stdout=subprocess.PIPE,check=True)
  doc[target]=(out/'links.md').read_text()
  obj=json.loads((out/'links.layout.json').read_bytes())
  assert url in json.dumps(obj)
  assert printed in doc[target] and 'account history' in doc[target]
  assert (url in doc[target])==(target=='rich')
  print(target,'ok')
 assert doc['plain']==doc['both']
