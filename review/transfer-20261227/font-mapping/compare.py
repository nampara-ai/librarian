"""Check every page, text projection and control, ignoring CLI timing metadata."""
import argparse
import json
from pathlib import Path


def compare(base, candidate, skip_reread=False):
    def inventory(folder):
        return {p.name.removesuffix('.layout.json') for p in folder.glob('*.layout.json')}

    names = inventory(base)
    assert names and names == inventory(candidate), (base, candidate)
    result = dict(documents=len(names), pages=0, markdown_changed=[], layout_changed=[],
                  page_changes=[], reread_words=0)
    for name in sorted(names):
        if (base / (name + '.md')).read_bytes() != (candidate / (name + '.md')).read_bytes():
            result['markdown_changed'].append(name)
        a, b = (json.loads((folder / (name + '.layout.json')).read_bytes())
                for folder in (base, candidate))
        assert a['source_blake3'] == b['source_blake3'], name
        assert len(a['pages']) == len(b['pages'])
        result['pages'] += len(a['pages'])
        for p, q in zip(a['pages'], b['pages']):
            result['reread_words'] += sum(bool(w.get('reread')) for w in q['words'])
            if skip_reread:
                for page in (p, q):
                    for w in page['words']:
                        w.pop('reread', None)
            if p != q:
                result['page_changes'].append([name, p['number']])
        if any(a[k] != b[k] for k in ('document', 'pages', 'outline', 'fonts')):
            result['layout_changed'].append(name)
    return result


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('before', type=Path)
    cli.add_argument('after', type=Path)
    cli.add_argument('groups', nargs='+')
    cli.add_argument('--skip-reread', action='store_true')
    args = cli.parse_args()
    print(json.dumps({g: compare(args.before / g, args.after / g, args.skip_reread)
                      for g in args.groups}, indent=2))
