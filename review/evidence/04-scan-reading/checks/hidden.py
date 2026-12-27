from pathlib import Path
import json
def eligible(f):
    return any(any(w.get('hidden') for w in page['words']) for page in json.loads(f.read_bytes())['pages'])
def search(folder):
    fs=list(folder.glob('*.layout.json'))
    assert len(fs)==len(list(folder.glob('*.md')))
    return len(fs),{f.name[:-len('.layout.json')] for f in fs if eligible(f)}
if __name__=='__main__':
 for g in [*Path('runs').glob('sprintfast*/text/md'),*Path('runs').glob('sprintfast*/table/md'),*Path('fresh-text/runs/fast').glob('*/md')]:
    n,a=search(g)
    print(g,n,len(a))
