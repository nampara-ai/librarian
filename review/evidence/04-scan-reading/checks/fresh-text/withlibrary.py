#!/usr/bin/env python3
"""Create an executable adapter for scorefresh.py that changes only the CLI library location."""
from pathlib import Path
import argparse,hashlib,json,os,shlex
def digest(p):
 with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def create():
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument('--library',type=Path,required=True)
 p.add_argument('--binary',type=Path,required=True)
 p.add_argument('--out',type=Path,required=True)
 args=p.parse_args()
 if not args.library.is_absolute():p.error('--library requires an absolute path')
 root=args.library.resolve(strict=True)
 binary=args.binary.resolve(strict=True)
 if not root.is_dir() or not (root/'engines').is_dir():p.error('supply a library with installed engines')
 if not os.access(binary,os.X_OK) or not binary.is_file():p.error('expected executable CLI')
 adapter=args.out.resolve()
 info=Path(str(adapter)+'.json')
 if info.exists() or adapter.exists():p.error('use a fresh --out path')
 sha=digest(binary)
 script=f'''#!/usr/bin/env bash
set -euo pipefail
# Actual CLI SHA-256 {sha}
if [[ "$#" -lt 2 || "$1" != "--library" || -z "$2" ]]; then
  printf '%s\\n' 'expected --library as the leading option pair' >&2
  exit 64
fi
shift 2
exec {shlex.quote(str(binary))} --library {shlex.quote(str(root))} "$@"
'''
 with adapter.open('x') as f:f.write(script)
 adapter.chmod(0o700)
 assets={str(f.relative_to(root)):digest(f) for f in sorted((root/'engines').rglob('*')) if f.is_file() and (f.suffix in ('.onnx','.yml') or f.name.startswith('libonnxruntime'))}
 metadata=dict(adapter=digest(adapter),binary=sha,engine_files=assets)
 with info.open('x') as f:json.dump(metadata,f,indent=2);f.write('\n')
 print(info)
if __name__=='__main__':create()
