"""Run the read-only CLI and verify coverage per publisher page before scoring."""
from pathlib import Path
import os
import subprocess
import json
import argparse
import fitz

def run(binary, source, dest, mode):
    files = sorted(source.glob('*.pdf'))
    if not files:
        raise ValueError(source)
    dest.mkdir(parents=True)
    for pdf in files:
        command = [binary, '--library', os.environ['LIB'], 'audit-digits', pdf,
                   '--amounts', '--pdfium', os.environ['PDFIUM']]
        if mode:
            command.append(mode)
        with fitz.open(pdf) as doc:
            expected = list(range(1, len(doc) + 1))
        data = json.loads(subprocess.check_output(command))
        if [p['page'] for p in data['pages']] != expected:
            raise ValueError(f'Incomplete page coverage for {pdf}')
        for p in data['pages']:
            found = [f for f in data['findings'] if f['page'] == p['page']]
            if p['flagged'] != len(found) or (p['skipped'] and found):
                raise ValueError(f'Inconsistent count for {pdf}')
            ix = [c['index'] for f in found for c in f['changes']]
            if len(set(ix)) != len(ix):
                raise ValueError(f'Repeated index in {pdf}')
        if sum(p['flagged'] for p in data['pages']) != len(data['findings']):
            raise ValueError(f'Unassigned finding for {pdf}')
        (dest/(pdf.stem+'.json')).write_text(json.dumps(data)+'\n')


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for arg in ('binary', 'source', 'dest'):
        cli.add_argument(arg, type=Path)
    modes = cli.add_mutually_exclusive_group()
    for mode in ['--shifted', '--private-use']:
        modes.add_argument(mode, dest='mode', action='store_const', const=mode)
    args = cli.parse_args()
    run(args.binary.resolve(), args.source, args.dest, args.mode)
