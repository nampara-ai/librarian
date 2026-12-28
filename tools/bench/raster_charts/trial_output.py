"""Keep results from individual raster chart trials separate."""

import argparse
import re
from pathlib import Path


def new_output(path: Path, parser: argparse.ArgumentParser) -> Path:
    try:
        path.mkdir(mode=0o700, parents=True)
    except FileExistsError:
        parser.error(f"--out already exists. Choose a new directory for this run. Kept {path}")
    return path.resolve()


def case_id(value: object) -> str:
    """Only an identifier, never a path, can become part of an output name."""
    if not isinstance(value, str) or not re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}", value):
        raise ValueError("Expected a short ASCII chart identifier without path separators")
    return value
