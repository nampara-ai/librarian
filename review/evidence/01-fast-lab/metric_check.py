"""Run pinned DP scorer's tree constructors. No substitute edit-distance code.
Uses only odd page numbers. Supply a trusted local checkout of Librarian.
"""
import ast, re, sys, hashlib
from pathlib import Path
from html import escape,unescape
from lxml import html
EXPECTED='d7b3688d004bc288e9d379325cf5435c1e594df2123b5f1c9e75535c66c1764d'
def run(source,gt):
    text=source.read_text()
    if hashlib.sha256(text.encode()).hexdigest()!=EXPECTED:raise ValueError("Use pinned score.py at e6cd05c")
    # Load only tree builders, with the exact th -> td normalization from teds.
    tree=ast.parse(text)
    keep={'split_row','is_separator','fit','tables_to_html','squash','Node','heading_tree','Cell','tokens','table_tree','wrap'}
    nodes=[n for n in tree.body if getattr(n,'name',None) in keep or (isinstance(n,ast.Assign) and getattr(n.targets[0],'id',None)=='HEADING_RE')]
    teds=next(n for n in tree.body if getattr(n,'name',None)=='teds')
    loop=next(n for n in teds.body if isinstance(n,ast.For))
    env=dict(re=re,escape=escape,unescape=unescape)
    exec(compile(ast.Module(nodes,type_ignores=[]),'score.py','exec'),env)
    norm=compile(ast.Module([loop],type_ignores=[]),'score.py','exec')
    def signature(n):
        return (n.tag,getattr(n,'text',None),getattr(n,'colspan',None),getattr(n,'rowspan',None),getattr(n,'content',None),tuple(map(signature,n.children)))
    def hs(md):return signature(env['heading_tree'](env['tables_to_html'](md)))
    def ts(t):
        def root():
            return html.fromstring(env['wrap'](t), parser=html.HTMLParser(remove_comments=True)).xpath('body/table')[0]
        env.update(pred=root(),true=root())
        exec(norm,env)
        return signature(env['table_tree'](env['pred'],False))
    assert hs('# Terms\n## Delay')==hs('### Terms\n# Delay')
    assert hs('# Terms\n## Delay')!=hs('# Terms\nDelay')
    assert ts('<table><tr><td>Tax</td></tr></table>')==ts('<table><tr><th>Tax</th></tr></table>')
    assert ts('<table><tr><td>Tax</td></tr></table>')!=ts('<table><tr><td>Fee</td></tr></table>')
    headers=changed=pages=table_count=cells=0
    for f in sorted(gt.glob('*.md')):
        if not int(f.stem)%2:continue
        pages+=1
        md=f.read_text()
        def swap(match):
            nonlocal changed
            changed+=1
            return '######' if len(match[1])==1 else '#'
        shifted,num=re.subn(r'^(#{1,6})(?=\s+)',swap,md,flags=re.M)
        if num:
            headers+=1
            assert hs(md)==hs(shifted)
        for t in re.findall(r'<table>.*?</table>',md,flags=re.I|re.S):
            # Toggle every cell tag while preserving spans, positions and contents.
            swapped,n=re.subn(r'(<\/?)t([dh])(?=[ >])',lambda m:m[1]+('th' if m[2]=='d' else 'td'),t)
            if n:
                assert ts(t)==ts(swapped)
                cells+=n//2
                table_count+=1
    assert pages==100
    print('dev pages',pages,'heading pages',headers,'markers changed',changed,'table tags toggled',cells,'in tables',table_count,'all compared trees identical')
if __name__=='__main__':run(Path(sys.argv[1])/'tools/bench/score.py',Path(sys.argv[2])/'ground-truth/markdown')
