import fitz,json,sys,pathlib
P=pathlib.Path
for g in sys.argv[1:]:
 for kind in ('slice','raster'):
  d=P(kind+g);(d/'pdfs').mkdir(exist_ok=True,parents=True)
  rows=[]
  for r in json.load(open(P(g)/'truth.json')):
   doc=fitz.open(P(g)/'pdfs'/(r['id']+'.pdf'));p=r['page']-1
   out=fitz.open();f=r['id']+'p'+str(p+1)
   if kind=='slice':out.insert_pdf(doc,from_page=p,to_page=p)
   else:
    im=doc[p].get_pixmap(dpi=160,alpha=False,colorspace=fitz.csGRAY)
    page=out.new_page(width=doc[p].rect.width,height=doc[p].rect.height); page.insert_image(page.rect,stream=im.tobytes('png'))
   out.save(d/'pdfs'/(f+'.pdf'),deflate=True,no_new_id=True);doc.close();out.close()
   rows.append(dict(r,id=f,page=1))
  (d/'truth.json').write_text(json.dumps(rows))
