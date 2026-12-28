"""Ablation on locked HTML regions. Remove inline XBRL, reparse under opaque names,
then count exact agreement between outputs from each tool on its two inputs.
"""

import argparse
import json
import subprocess
import tempfile
from collections import Counter
from hashlib import sha256
from pathlib import Path

import record_external as primary
import record_external_archive as archive
import record_external_fresh as fresh
import record_external_peer as peer
import record_external_retro as retro
import record_external_scale as scale
from blake3 import blake3
from lxml import etree
from record_external_cached import projection

HTML = {"http://www.w3.org/1999/xhtml", None}
KEEP = {
    "align",
    "bgcolor",
    "border",
    "cellpadding",
    "cellspacing",
    "colspan",
    "dir",
    "height",
    "rowspan",
    "scope",
    "style",
    "valign",
    "width",
}


def cells(root):
    return [
        (etree.QName(c).localname, c.get("rowspan"), c.get("colspan"), "".join(c.itertext()))
        for c in root.iter("{*}td", "{*}th")
    ]


def strip(raw, stats):
    root = etree.fromstring(
        raw,
        parser=etree.XMLParser(
            resolve_entities=False, no_network=True, remove_comments=True, remove_pis=True
        ),
    )
    initial = cells(root)
    foreign = set()
    for e in root.iter():
        q = etree.QName(e)
        if q.namespace not in HTML:
            stats["foreign_elements"] += 1
            stats["styled_foreign"] += int("style" in e.attrib)
            foreign.add(e.tag)
            continue
        for name in tuple(e.attrib):
            if name not in KEEP:
                del e.attrib[name]
    if not foreign:
        raise ValueError("No namespace-qualified tags to strip")
    etree.strip_tags(root, *foreign)
    etree.cleanup_namespaces(root)
    clean = etree.tostring(root, encoding="utf-8", with_tail=False)
    check = etree.fromstring(clean, parser=etree.XMLParser(resolve_entities=False, no_network=True))
    if cells(check) != initial:
        raise ValueError("The metadata ablation altered cell text, order or spans")
    if any(etree.QName(e).namespace not in HTML or set(e.attrib) - KEEP for e in check.iter()):
        raise ValueError("Foreign markup retained")
    stats["cells"] += len(initial)
    return clean


def verified(root, names):
    rows = [
        json.loads(line) for line in (root / "raw/librarian-parse.jsonl").read_text().splitlines()
    ]
    if len(rows) != len(names) or {r["name"] for r in rows} != set(names):
        raise ValueError("Incomplete parse")
    result = {}
    for r in rows:
        name = r["name"]
        sr = r["result"]
        file = root / "input" / (name + ".html")
        layout = root / "raw" / (name + ".layout.json")
        digest = blake3(layout.read_bytes()).hexdigest()
        source = blake3(file.read_bytes()).hexdigest()
        if (
            r["status"] != "parsed"
            or sr.get("note")
            or sr.get("already_parsed")
            or sr["attempts"] != 1
            or sr["source_blake3"] != source
            or sr["layout_blake3"] != digest
        ):
            raise ValueError("Bad receipt or parse digest")
        result[name] = (file, layout, digest, source)
    return [result[name] for name in names]


def run(args, temp):
    peer.verify(args.peer)
    next(
        module for module in (fresh, scale, retro, archive) if args.group in module.GROUPS
    ).register()
    root = args.work / args.group
    names = sorted(primary.checked(root, args.group))
    stats = Counter(regions=len(names))
    inputs = temp / "input"
    inputs.mkdir()
    codes = []
    locked = sha256()
    original = verified(root, names)
    for i, (file, *_) in enumerate(original):
        code = f"region{i:06d}"
        data = strip(file.read_bytes(), stats)
        (inputs / (code + ".html")).write_bytes(data)
        locked.update(sha256(data).digest())
        codes.append(code)
    pins = {
        str(k): sha256(v.read_bytes()).hexdigest()
        for k, v in [("app", args.app), ("reader", args.reader)]
    }
    subprocess.run(  # noqa: S603 - explicit local parser executable and fixed switches
        [
            args.app,
            "--library",
            temp / "private",
            "parse",
            inputs,
            "-o",
            temp / "raw",
            "--pdfium",
            args.pdfium,
            "--create-output",
            "--words",
            "--furniture",
            "--link-labels",
            "--jobs",
            "1",
            "--json",
        ],
        check=True,
        capture_output=True,
        timeout=300,
    )
    blind = verified(temp, codes)
    a, b = (
        peer.batch_peer(args, [x[0] for x in series], Counter()) for series in (original, blind)
    )
    for (_, *old), (_, *new), peer_old, peer_new in zip(original, blind, a, b, strict=True):
        first, second = (projection(args.reader, *parts) for parts in (old, new))
        stats["reader_equal"] += first == second
        stats["reader_fields_equal"] += list(peer.librarian(first)) == list(peer.librarian(second))
        stats["peer_equal"] += peer_old == peer_new
        stats["peer_fields_equal"] += list(peer.tablextract(peer_old)) == list(
            peer.tablextract(peer_new)
        )
    if any(sha256(getattr(args, k).read_bytes()).hexdigest() != v for k, v in pins.items()):
        raise ValueError("Reader or parser changed during audit")
    peer.verify(args.peer)
    return {
        "group": args.group,
        "input": primary.LOCK[args.group],
        "stripped": locked.hexdigest(),
        "peer": peer.PEER,
        "binaries": pins,
        "counts": stats,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "group", choices=fresh.GROUPS | scale.GROUPS | retro.GROUPS | archive.GROUPS
    )
    parser.add_argument("--work", type=Path, default=Path("."))
    for name in ["app", "pdfium", "peer", "reader"]:
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=args.work) as tmp:
        print(json.dumps(run(args, Path(tmp)), indent=2))


if __name__ == "__main__":
    main()
