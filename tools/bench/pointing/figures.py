"""The figures of section 7.17 from two runs of one build. usage: figures.py RUN_OCR RUN_FAST"""
import json,sys,re,collections
sys.path[:0]=['.','scorer']
import score,split
from pathlib import Path
R=dict(zip(('default','--fast'),sys.argv[1:3])); C=collections.defaultdict(collections.Counter); M=collections.defaultdict(collections.Counter); U=collections.defaultdict(collections.Counter); not_given=collections.defaultdict(collections.Counter)
for name,O in R.items():
    t=open(O+'.txt').read(); g=lambda k:[x for x in re.findall(k+r'\s+by type\s+([\d.]+)%\s+pooled\s+([\d.]+)%',t)][0]; e,w,a,ri,fi=[g(k) for k in ('exact','wrong','abstained','right, of the values given','filled in where nothing belongs')]; f=re.search(r'F1 by type ([\d.]+) \(all null ([\d.]+)',t)
    print(f"| {name} | {e[0]} % | {w[0]} % | {a[0]} % | {ri[0]} % | {fi[0]} % | {f[1]} |   pooled exact {e[1]} wrong {w[1]} right {ri[1]}; all null {f[2]}")
    for r in split.load():
        p=Path(O)/f"{score.name(r['id'])}.json"
        if not p.exists(): continue
        B=json.load(open(p)); FB={x['path']:x for x in B['fields']}
        for kind,gp,q,tv,pv in score.score(r,B['data'])[2]:
            if kind=='abstained': not_given[name]['list' if '[' in str(gp) else 'single']+=1
            x=FB.get(score.pointer(q)) if q else None
            if not x or x['status']!='found': continue
            what='cell' if x.get('place')=='cell' else 'single'; c=x['confidence']; b='0.9 to 1' if c>=.9 else '0.8 to 0.9' if c>=.8 else '0.7 to 0.8' if c>=.7 else '0.5 to 0.7' if c>=.5 else 'below 0.5'
            C[(b,what,name)][kind]+=1; M[(what,name,'mark' if x.get('review') else 'none')][kind]+=1
            if 'unreliable_text' in (x.get('review') or []): U[(what,name)][kind]+=1
s=lambda v:f"{100*v['exact']/max(1,sum(v.values())):.0f} % of {sum(v.values()):,}"
for b in ('0.9 to 1','0.8 to 0.9','0.7 to 0.8','0.5 to 0.7','below 0.5'): print('|',b,'|',' | '.join(s(C[(b,w,n)]) for w in ('single','cell') for n in R),'|')
for w in ('single','cell'):
    for n in R: print(w,n,'without',f"{sum(M[(w,n,'none')].values()):,} {100*M[(w,n,'none')]['exact']/max(1,sum(M[(w,n,'none')].values())):.1f}%",'with',f"{sum(M[(w,n,'mark')].values()):,} {100*M[(w,n,'mark')]['exact']/max(1,sum(M[(w,n,'mark')].values())):.1f}%",'unreliable',s(U[(w,n)]))
for n in R: v=not_given[n]; print(n,'true values not given: in lists',v['list'],'single',v['single'],f"{100*v['list']/max(1,sum(v.values())):.0f}% in lists")
