"""Run the native-font trial. Invoke from the scratch directory after input preparation."""
from pathlib import Path
import argparse
import os
import subprocess

GROUPS = {
    'fontbench': 'development/financial_tables',
    'fontblind': 'public/pdfs',
    'realsingle': 'public/single',
    'realpaired': 'public/paired',
    'realconflict': 'public/conflict',
    'fontdisjoint': 'control/pdfs',
    'fontpairs': 'synthetic/corpus/pdfs',
}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("executable", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    binary = args.executable.resolve(strict=True)
    args.output.mkdir()
    library = str(Path(os.environ['LIB']).resolve(strict=True))
    engine = str(Path(os.environ['PDFIUM']).resolve(strict=True))
    environment = dict(os.environ, OMP_NUM_THREADS='1', OPENBLAS_NUM_THREADS='1', PATH='/nonexistent')
    for group, source in GROUPS.items():
        dest = args.output / group
        dest.mkdir()
        expected = {p.stem for p in Path(source).glob('*.pdf')}
        if not expected:
            raise ValueError(f"No PDF files for {group}")
        with (dest/'stdout').open('w') as out, (dest/'stderr').open('w') as err:
            subprocess.run([binary, '--library', library, 'parse', source, '-o', dest,
                            '--create-output', '--words', '--json', '--furniture',
                            '--page-markers', '--jobs', '1', '--pdfium', engine],
                           env=environment, check=True, stdout=out, stderr=err)
        found = {p.name.removesuffix('.layout.json') for p in dest.glob('*.layout.json')}
        if found != expected:
            raise ValueError(f"Coverage changed in {group}: {expected ^ found}")
        print(group, len(found), flush=True)


if __name__ == '__main__':
    main()
