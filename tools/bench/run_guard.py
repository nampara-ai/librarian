import collections
import os
import stat
import subprocess
import unicodedata
from pathlib import Path

MARKER = ".run-guard"


def fail(message):
    raise SystemExit(f"error: {message}")


def _chain(path):
    real = Path(path).resolve()
    found = []
    for folder in (real, *real.parents):
        try:
            info = folder.stat()
        except FileNotFoundError:
            continue
        found.append((info.st_dev, info.st_ino))
    return found


def _regular(path):
    try:
        return stat.S_ISREG(path.lstat().st_mode)
    except OSError:
        return False


def _key(path):
    return unicodedata.normalize("NFD", path.stem).casefold()


def _some(names):
    names = sorted(names)
    return ", ".join(names[:3]) + (f" and {len(names) - 3} more" if len(names) > 3 else "")


def pdfs(folder):
    folder = Path(folder)
    try:
        found = sorted(p for p in folder.iterdir() if p.suffix.lower() == ".pdf" and not p.is_dir())
    except OSError as error:
        fail(f"cannot read {folder}: {error}")
    if not found:
        fail(f"no PDF files found in {folder}")
    if not all(_regular(p) for p in found):
        fail("expected regular PDF files, without links or special files")
    stems = collections.Counter(map(_key, found))
    clashes = [p.name for p in found if stems[_key(p)] > 1]
    if clashes:
        fail(f"these PDFs would write the same output file: {_some(clashes)}")
    return found


def claim(out, *inputs):
    out = Path(out).absolute()
    if out.is_symlink():
        fail(f"{out} is a link; choose a real folder")
    above = _chain(out)
    for source in inputs:
        if not Path(source).exists():
            fail(f"{source} does not exist")
        chain = _chain(source)
        if chain[0] in above or (out.exists() and above[0] in chain):
            fail(f"{out} overlaps the input folder {source}")
    try:
        out.mkdir(parents=True)
    except FileExistsError:
        pass
    except OSError as error:
        fail(f"cannot create {out}: {error}")
    if out.is_symlink() or not out.is_dir():
        fail(f"{out} is not a folder")
    try:
        if any(out.iterdir()):
            fail(f"{out} is not empty. Choose an empty or new folder")
        os.close(os.open(out / MARKER, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600))
    except FileExistsError:
        fail(f"{out} is in use by another run or was used before; choose an empty or new folder")
    except OSError as error:
        fail(f"cannot use {out}: {error}")
    if os.listdir(out) != [MARKER]:
        os.unlink(out / MARKER)
        fail(f"{out} is not empty; choose an empty or new folder")
    return out


def execute(command):
    try:
        run = subprocess.run([str(part) for part in command], capture_output=True,
                             text=True, errors="replace")
    except OSError as error:
        fail(f"cannot start {command[0]}: {error}")
    if run.returncode:
        fail(f"{command[0]} exited with {run.returncode}: "
             f"{(run.stderr.strip() or run.stdout.strip())[-600:]}")
    return run


def markdown(folder, sources=None):
    md = Path(folder)
    if md.is_symlink() or not md.is_dir():
        fail(f"expected a Markdown folder at {md}")
    files = sorted(p for p in md.iterdir() if p.suffix.lower() == ".md")
    if not files or any(p.suffix != ".md" or not _regular(p) for p in files):
        fail(f"expected regular .md files in {md}")
    if sources is not None:
        expected = {p.stem + ".md" for p in sources}
        found = {p.name for p in files}
        if found != expected:
            fail(f"wrong Markdown set at {md}: {len(expected - found)} missing, "
                 f"{len(found - expected)} unexpected")
    return files


def parse(command, sources, md):
    run = execute(command)
    markdown(md, sources)
    return run
