#!/usr/bin/env python3
"""Ceiling of a perfect page router: the best engine of every page against the best single engine.
usage: oracle.py PART METRIC NAME=RUN...     RUN is a folder that holds pages.json (frontier.py, rivals.py).
Names that begin with "ours" are this parser's configurations, with "open-" engines that can run locally."""
import json, sys, itertools
part, metric = sys.argv[1:3]
E={}
for a in sys.argv[3:]:
    n,p=a.split('=')
    try: E[n]=json.load(open(p+'/pages.json'))
    except FileNotFoundError: print('no scores yet:',n)
pages=sorted(set().union(*[set(d) for d in E.values()]))
v={n:{k:(d.get(k) or {}).get(metric) or 0 for k in pages} for n,d in E.items()}
m=lambda f:sum(f(k) for k in pages)/len(pages)
print(part,metric,'pages',len(pages))
for n in sorted(v,key=lambda n:-m(lambda k:v[n][k])): print(f'  {n:24}{m(lambda k:v[n][k]):.4f}   alone best on {sum(all(v[n][k]>v[o][k]+1e-9 for o in v if o!=n) for k in pages)} pages')
def best(ns): return m(lambda k:max(v[n][k] for n in ns))
print('  perfect router, all       ',round(best(list(v)),4))
ours=[n for n in v if n.startswith('ours')]; local=ours+[n for n in v if n.startswith('open-')]
if ours: print('  perfect router, ours only ',round(best(ours),4))
if len(local)>len(ours): print('  perfect router, ours+open ',round(best(local),4))
for k in (2,3):
    if len(local)>k: c=max(itertools.combinations(local,k),key=best); print(f'  best {k} local together     ',round(best(c),4),c)
print('  pages where every engine is below 0.5:',sum(max(v[n][k] for n in v)<0.5 for k in pages))
