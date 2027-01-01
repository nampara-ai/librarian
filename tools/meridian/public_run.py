"""Read only the declared physical page numbers in an independent public manifest."""

import argparse
import json
from pathlib import Path
from types import SimpleNamespace

if __package__:
    from .capture import digest
    from .meridian import run
else:
    from capture import digest

    from meridian import run


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("manifest", type=Path)
    p.add_argument("pdfs", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--model", type=Path)
    p.add_argument("--dpi", type=int, default=144)
    a = p.parse_args()
    if not 36 <= a.dpi <= 600:
        p.error("expected 36..600 DPI")
    sources = json.loads(a.manifest.read_text())["documents"]
    for d in sources:
        if Path(d["id"]).name != d["id"] or d["id"] in ("", "..", "."):
            raise ValueError("invalid source name")
        src = a.pdfs / (d["id"] + ".pdf")
        if digest(src) != d["sha256"]:
            raise ValueError("unexpected input digest")
        pages = ",".join(str(x["physical_page"]) for x in d["pages"])
        args = SimpleNamespace(
            input=src,
            out=a.out / d["id"],
            pages=pages,
            model=a.model,
            lang="eng",
            trusted_native=False,
            dpi=a.dpi,
            no_images=True,
            crops=8,
            layout=None,
        )
        print(d["id"], flush=True)
        print("exit", run(args), flush=True)


if __name__ == "__main__":
    main()
