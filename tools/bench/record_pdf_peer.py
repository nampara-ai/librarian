"""Check both JSON representations with identical reference tuples.

Supply an external Tablextract checkout at 8e5d296, with its locked packages
and PDF.js patch installed. The driver imports its PDF entry point in Node 24.
No peer scoring functions or labels are used. This checks returned associations.
The companion record_pdf.py checks source locations and explicit blank cells.
"""
import argparse
import json
import subprocess
from collections import Counter
from pathlib import Path

from blake3 import blake3
from record_pdf import checked

PEER = "8e5d29663fef26ef8d7f3cb032656dd9105bdc09"
DRIVER = """
import {extractPdf} from './src/pdf/index.ts';
import fs from 'node:fs';
const outputs=[];
for (const path of process.argv.slice(1)) {
 const bytes = new Uint8Array(fs.readFileSync(path));
 const errors=[];
 const data=await extractPdf(bytes,{onError:e=>errors.push(String(e))});
 outputs.push({data, errors:errors.length});
}
console.log(JSON.stringify(outputs))
"""


def truth(page):
    return Counter((tuple(page["paths"][0]), row["values"][0], tuple(path), text,
                    row["total"], (row["section"],) if row["section"] else ())
                   for row in page["body"]
                   for text, path in zip(row["values"][1:], page["paths"][1:], strict=True) if text)


def peer(tables):
    for table in tables:
        if table["kind"] != "data":
            continue
        paths = table["columns"]
        by_key = {" > ".join(p): tuple(p) for p in paths}
        if table["orientation"] != "columns" or not paths or len(by_key) != len(paths):
            # These forms require unique columns. Ambiguous paths receive no credit.
            continue
        label = " > ".join(paths[0])
        for row in table["records"]:
            cells = row["cells"]
            for k, text in cells.items():
                if k != label and text:
                    yield (tuple(paths[0]), cells.get(label), by_key.get(k), text,
                           row.get("total", False), tuple(row["path"]))


def ours(tables):
    for table in tables:
        paths = {x["col"]: tuple(x["path"]) for x in table["columns"]}
        names = {r["row"]: c["text"] for r in table["records"] for c in r["cells"] if c["col"] == 0}
        for row in table["records"]:
            if row["role"] not in ("data", "total"):
                continue
            sections = tuple(names.get(i) for i in row["section_rows"])
            for c in row["cells"]:
                if c["col"] and c["text"]:
                    yield (paths[0], names.get(row["row"]), paths[c["col"]], c["text"],
                           row["role"] == "total", sections)


def run_peer(checkout, files):
    rev = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=checkout, text=True)
    if rev.strip() != PEER:
        raise ValueError("Unexpected peer version")
    run = subprocess.run(["node", "--experimental-strip-types", "--input-type=module", "-e", DRIVER, *files],
                         cwd=checkout, capture_output=True, check=True, timeout=120)
    outputs = json.loads(run.stdout)
    if any(o["errors"] for o in outputs):
        raise ValueError("Peer reported a PDF error")
    return [o["data"] for o in outputs]


def compare(args):
    pages = checked(args.root, args.split)
    files = [(args.root / "pdfs" / (k+".pdf")).resolve() for k in pages]
    outputs = run_peer(args.peer, files)
    scores = {"librarian": Counter(), "tablextract": Counter()}
    for (name, data), output in zip(pages.items(), outputs, strict=True):
        path = args.layouts / (name + ".layout.json")
        digest = blake3(path.read_bytes()).hexdigest()
        run = subprocess.run([args.records, "records", path, "--expect-layout", digest],
                             capture_output=True, check=True, timeout=30)
        report = json.loads(run.stdout)
        if report["layout_blake3"] != digest or report["source_blake3"] != data["source"]:
            raise ValueError("Mismatched artifacts")
        gold = truth(data)
        for tool, claims in (("tablextract", peer(output)), ("librarian", ours(report["tables"]))):
            actual = Counter(claims)
            scores[tool].update(pages=1, expected=gold.total(), emitted=actual.total(),
                                matched=(actual & gold).total(), exact=int(actual == gold))
    return scores


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("split", choices=("dev", "reserved"))
    cli.add_argument("root", type=Path)
    cli.add_argument("--peer", type=Path, required=True)
    cli.add_argument("--records", type=Path, required=True)
    cli.add_argument("--layouts", type=Path, required=True)
    print(json.dumps(compare(cli.parse_args()), indent=2))
