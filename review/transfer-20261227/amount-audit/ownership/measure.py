"""Run either executable on prepared PDFs. No references or page rectangles reach the reader."""
import argparse
import json
import os
from pathlib import Path
import subprocess


def run(binary, public, synthetic, control, dest, cells):
    dirs = dict(original=public/'original', altered=public/'altered',
                authored=synthetic/'pdfs', shifted=synthetic/'pdfs',
                controls=control/'original', full=control/'pdfs')
    for group, folder in dirs.items():
        (dest/group).mkdir(parents=True)
        for pdf in sorted(folder.glob('*.pdf')):
            command = [binary.resolve(), '--library', os.environ['LIB'],
                       'audit-digits', pdf.resolve(), '--amounts', '--pdfium', os.environ['PDFIUM']]
            if cells:
                command.append('--cells')
            if group == 'shifted':
                command.append('--shifted')
            data = json.loads(subprocess.check_output(command))
            (dest/group/(pdf.stem+'.json')).write_text(json.dumps(data)+'\n')
        print(group, flush=True)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description=__doc__)
    for arg in ('binary', 'public', 'synthetic', 'control', 'dest'):
        cli.add_argument(arg, type=Path)
    cli.add_argument('--cells', action='store_true')
    run(**vars(cli.parse_args()))
