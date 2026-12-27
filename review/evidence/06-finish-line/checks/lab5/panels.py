import subprocess,json,pathlib,tempfile,os,re
P=pathlib.Path;w=P.cwd()
r={}
for typ,src in [('ordered','ordernew'),('ctrls','ctrlnew'),('forms','newforms')]:
 origin=w/'geom5'/typ
 prior=w/'geom5'/src
 with tempfile.TemporaryDirectory()as tmp:
  out=P(tmp)/'out'
  cmd=[w/'race-opt','--library',P(tmp)/'empty','parse',origin,'--plain','--words','--furniture','--json','--jobs','1','--create-output','--pdfium',os.environ['PDFIUM'],'-o',out]
  a=subprocess.run(cmd,stdout=subprocess.PIPE,check=True)
  n=len(list(origin.glob('*.pdf')))
  assert len(a.stdout.splitlines())==n==len(list(out.glob('*.md')))
  r[typ]=dict(inputs=n,matching_exploratory_outputs=sum(f.read_bytes()==(prior/f.name).read_bytes()for f in out.glob('*.md')))
  if typ=='ordered':
   d=json.loads((w/'geom5'/'ordered-lock.json').read_bytes())
   for i,ref in enumerate(d):
    actual=' '.join(re.findall(r'[a-zA-Z]+',(out/f'panels-{i}.md').read_text()))
    assert sorted(actual.split())==sorted(ref['expected'].split())
    ref['hit']=actual==ref['expected']
   for gap in (5,20,54,113):r[typ][f'correct_gap_{gap}']=sum(x['hit']for x in d if x['gap']==gap)
  print(typ,r[typ],flush=True)
(w/'lab5/panels.json').write_text(json.dumps(r,indent=2))
