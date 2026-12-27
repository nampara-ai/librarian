"""Sample previously unused arXiv versions. Derive title and visual evidence before parsing."""
from scan import *
import time
def style(page):
 spans=[]
 for b in page.get_text('dict',flags=fitz.TEXTFLAGS_DICT&~fitz.TEXT_PRESERVE_IMAGES)['blocks']:
  for ln in b.get('lines',[]):
   for s in ln['spans']:
    t=normalized(s['text']);bld=bool(s['flags']&16);ital=bool(s['flags']&2)
    if len(t)>=8:spans.append((t,bld,ital))
 whole=normalized(page.get_text())
 eligible=[x for x in spans if whole.count(x[0])==1]
 return {z:sorted(set(t for t,b,i in eligible if (b,i)==pr),key=rank)[:20] for z,pr in [('bold',(True,False)),('italic',(False,True)),('plain',(False,False))]}
def one(doc_id,url,target,a,seen):
 with fitz.open(target)as pdf:
  if pdf.needs_pass or not 5<=len(pdf)<=70:return []
  toc=pdf.get_toc()
  if len(toc)<5:return []
  pages={};text={}
  for depth,name,p in toc:
   if p<1 or p>len(pdf):continue
   if p not in text:text[p]=normalized(pdf[p-1].get_text())
   t=normalized(name)
   found=len(t)>=5 and t in text[p]
   pages.setdefault(p,[]).append((found,name))
  if sum(match for arr in pages.values()for match,_ in arr)<.75*len(toc):return []
  pos=[];neg=[]
  for p in range(2,max(pages)) if pages else []:
   if p not in text:text[p]=normalized(pdf[p-1].get_text())
   if len(text[p])<450:continue
   if p in pages:
    if all(found for found,_ in pages[p]):pos.append(p)
   else:neg.append(p)
  if not pos:return []
  selected=[]
  for candidates,limit in [(pos,3),(neg,1)]:
   for p in sorted(candidates,key=lambda j:rank(f'{doc_id}:{j}')):
    if not limit or not selected and candidates is neg:break
    with fitz.open()as body:
     body.insert_pdf(pdf,from_page=p-1,to_page=p-1,links=False,annots=False,widgets=False)
     assert not body.get_toc()
     blob=body.tobytes(garbage=4,no_new_id=True,deflate=True)
     if len(blob)>950000 or not check(a,seen,screen(body[0])):continue
     typ=style(body[0])
    key='r'+rank(f'{doc_id}:{p}')[:15]
    out=P/'native'/(key+'.pdf');out.write_bytes(blob)
    selected.append(dict(key=key,cluster=doc_id,kind='arXiv',page=p,url=url,source_sha256=sha(target),pdf_sha256=sha(out),targets=[s for _,s in pages.get(p,[])],style=typ))
    limit-=1
  return selected
def main():
 (P/'native').mkdir(exist_ok=True)
 a=prior();seen=[];selected=[];t=0.
 ids={v['source_id'].split('v')[0]for v in json.load(open(W/'headset4'/'native-select.json'))['sources']}
 target=P/'paper.pdf'
 for n in range(40):
  if len(selected)>=32:break
  d='{:04d}.{:05d}'.format(2401+n%12 if n%24<12 else 2501+n%12,1+int(rank('doc'+str(n))[:10],16)%10999)
  if d in ids:continue
  doc=d+'v1';source='https://arxiv.org/pdf/'+doc
  time.sleep(max(0,3.3-(time.monotonic()-t)));t=time.monotonic()
  rc=subprocess.run(['curl','-sfL','--max-filesize','4194304','--max-time','14','--connect-timeout','7','-o',str(target),source]).returncode
  if not rc:selected.extend(one(doc,source,target,a,seen))
  target.unlink(missing_ok=True)
  print(n,'kept',len(selected),flush=True)
 count=Counter()
 for x in selected:
  for k,v in x['style'].items():count[k]+=len(v)
 print(len(selected),len(set(e['cluster'] for e in selected)),count)
 with (P/'native.json').open('x')as f:json.dump(dict(sources=selected,earlier_screened=len(a),prior_hash=sha(W/'fresh-text/prior.npz')),f,indent=2)
if __name__=='__main__':main()
