"""Collect reports separately. The CLI receives each PDF in isolation."""
import argparse
import json
import os
from pathlib import Path
import subprocess


def measure(binary, source, out, shifted):
    files = sorted(source.glob('*.pdf'))
    if not files:
        raise ValueError(source)
    out.mkdir(parents=True)
    for pdf in files:
        args = [binary.resolve(), '--library', os.environ['LIB'], 'audit-digits',
                pdf.resolve(), '--amounts', '--cells', '--pdfium', os.environ['PDFIUM']]
        if shifted:
            args.append('--shifted')
        data = json.loads(subprocess.check_output(args))
        (out/(pdf.stem+'.json')).write_text(json.dumps(data)+'\n')
    print(out, len(files), flush=True)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for name in ('binary','source','out'):
        cli.add_argument(name, type=Path)
    cli.add_argument('--shifted', action='store_true')
    measure(**vars(cli.parse_args()))
