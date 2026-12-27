"""Additional lab diagnostic, run beside omni/ . Count exact structured
cell text matches per page without regard to order or column. Normalize
whitespace and Unicode compatibility characters. Preserve case, currency,
signs, punctuation and decimal points. Include repeated cells separately.
On pages with gold tables, restrict reference and prediction to nonblank
text. On the remaining pages report the count with predicted tables.
"""
from pathlib import Path
from bs4 import BeautifulSoup
from collections import Counter
import json, sys, unicodedata

def norm(t):
    return ' '.join(unicodedata.normalize('NFKC',t).split())

def evaluate(profile):
    per_type={'all':Counter(),'numeric':Counter()}
    support=Counter()
    for e in json.load(open('omni/ground.json')):
        stem=Path(e['page_info']['image_path']).stem
        obj=json.load(open(Path('exams',profile,'md',stem+'.layout.json')))
        tables=[elem for elem in obj['document']['elements'] if elem['role']=='table']
        gold=[x['html'] for x in e['layout_dets'] if x['category_type']=='table'
              and not x.get('ignore') and x.get('html')]
        if not gold:
            support['pages_without_scored_tables']+=1
            support['without_scored_tables_with_predictions']+=bool(tables)
            continue
        support['pages_with_scored_tables']+=1
        support['with_scored_tables_with_predictions']+=bool(tables)
        truth=Counter(filter(None,(norm(x.get_text()) for html in gold for x in BeautifulSoup(html,'html.parser').find_all(['td','th']))))
        predicted=Counter(filter(None,(norm(c['text']) for t in tables for c in t['cells'])))
        for kind,metrics in per_type.items():
            def chosen(vals):
                if kind=='all':return vals
                return Counter({k:v for k,v in vals.items() if any(c.isdigit() for c in k) and not any(c.isalpha() for c in k)})
            a,b=chosen(truth),chosen(predicted)
            metrics['gold']+=a.total()
            metrics['pred']+=b.total()
            metrics['match']+=(a&b).total()
    for metrics in per_type.values():
        metrics['precision']=metrics['match']/max(1,metrics['pred'])
        metrics['recall']=metrics['match']/max(1,metrics['gold'])
        metrics['micro_f1']=2*metrics['match']/max(1,metrics['gold']+metrics['pred'])
    return {'coverage':dict(support),'cells':dict(per_type)}
if __name__=='__main__':print(json.dumps({k:evaluate(k) for k in sys.argv[1:]},indent=2))
