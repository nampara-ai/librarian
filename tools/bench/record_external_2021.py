"""Registered 2021 SEC transfer trial. Run four stages in a private work directory.

Sources prints the hashes, URLs and local filenames. Prepare uses local originals.
Parse builds shared baseline layouts. Score emits aggregates from the previous
study's unmodified scorers and repeats the metadata-stripping control.
"""

import argparse
import json
import subprocess
import tempfile
from collections import Counter
from hashlib import sha256
from pathlib import Path
from shutil import copyfile
from types import SimpleNamespace
from unittest.mock import patch

import record_delivery as joint
import record_external as primary
import record_external_blind as blind
import record_external_pair as pair
import record_external_peer as peer
import record_workbook_addresses as addresses
import record_workbooks as books
from record_external_visible import visible

GROUPS = {
    "alder": [
        "macys",
        "hp",
        "panw",
        "exxon",
        "amgen",
        "uber",
        "wdc",
        "adobe",
        "agilent",
        "key",
        "zillow",
        "zoetis",
        "amat",
        "avgo",
        "low",
        "visa",
    ],
    "cedar": ["smci", "twlo", "pltr", "nvax"],
}

SCALE = {"alder": "6", "cedar": "3"}

INPUTS = {
    "macys": [
        "794367/000156459021016119/m-10k_20210130.htm",
        "9640d0a2ebc1b6118d68fc67a86b5432c6426d932cc0c7c43c662f97518af528",
        "ec593ed6ed2a08a749e2b18139e32f9e7a4aa077040e43c4c3698a2d40b11f0a",
    ],
    "hp": [
        "47217/000004721721000060/hpq-20211031.htm",
        "29711e590d902fb6570e36a18d8259449027affa3b7d1d541a001fc9f3084577",
        "62992ded5f48a3e6a308bce2bce0ad806e8dfa7b4001ae8a48e6669846d3bf1c",
    ],
    "panw": [
        "1327567/000132756721000029/panw-20210731.htm",
        "cf5293328ea424acd83ca1f2d7447c0246c14d5dcdf531ba775aefbcca354a5a",
        "a8a9f6aea56f595c45c242859a5f9c71e8848f58b5f961cb66c961974ede207a",
    ],
    "exxon": [
        "34088/000003408822000011/xom-20211231.htm",
        "21b11209c2e775c3530c59b87a2cc986ec3c4bb99d751292b67914e289ff6bf6",
        "cee1b6882d488417169943aed190ce08348277a2e2621efb35374e2a5b4f30fa",
    ],
    "amgen": [
        "318154/000031815422000010/amgn-20211231.htm",
        "978e6430605c8b13537c080c3b80229c13d4f9624ece432c730454ac261f65d0",
        "4e3aa49e8dccca8e7c5f011326de32af46dbf34dffb183bcb425a401ca31c4e4",
    ],
    "uber": [
        "1543151/000154315122000008/uber-20211231.htm",
        "3d4cfc154c677e549bc15801e374353758aa57cd85d13b1c31cd78bb682822fe",
        "c8b17e22e844b6024918a22c204f2026d70fabe3f43578b871b8fecd8bf57d51",
    ],
    "wdc": [
        "106040/000010604021000040/wdc-20210702.htm",
        "696c1e11d6a84cf6605d1b2c778542cdeedc3cca0af724f8d4535e562ed9b73e",
        "76bde09f4081ede9896b2ef9b853742f4c016f7c3f230912a2bdbfe2661a473e",
    ],
    "adobe": [
        "796343/000079634322000032/adbe-20211203.htm",
        "54ccc26a7805cfc5dd31890b04b96821896e6f97cea73f974ae54f6423770024",
        "37e1fd53e794f4b7ff935a79a8f9a2c15bfcfe92f00e87b128ae4639f54ed7ab",
    ],
    "agilent": [
        "1090872/000109087221000027/a-20211031.htm",
        "9ae252586ee4fe44fd84ab4ffdbef78e8d15c6339d5b59b07b8ebc5ee973ef31",
        "3f604b0ee7c917308a35ac6bf033e557c9ed51afdc28731c7a551cdab091a14d",
    ],
    "key": [
        "91576/000009157622000029/key-20211231.htm",
        "7220bf92cc79954fb1755f97dd7d9d3aba2c835a1a30df81285699f696422ee1",
        "9fbff7e2a55b72e973ff3c372a7b6efb08e9e2e230676a134b0f8c6a80e5694c",
    ],
    "zillow": [
        "1617640/000161764022000013/z-20211231.htm",
        "ba748f40fe998ac5f10a423acfcf2fc05f37713d57b4636cc1c053f22a6bb59e",
        "f090bd5885067d6c74b5dd97c0925d3cf10e0d771a5761eb5a131b48ea775ec3",
    ],
    "zoetis": [
        "1555280/000155528022000078/zts-20211231.htm",
        "c35f7c011d72c8b14cef1e92af4614d4a29440c8fc2702fe00eb8bf4f26e174e",
        "33f99caf10e3e3bedf8780782858c492b95e9a32d96727e3573ed977ec0a4121",
    ],
    "amat": [
        "6951/000000695121000043/amat-20211031.htm",
        "358c8229d17e0c84c917e4f8b1c4e4cf476f89b5ef5c301d9ab2095baa804536",
        "3045500d4c6603bc034cf2328334f3537ec0d2b59c10b014a12675989663035a",
    ],
    "avgo": [
        "1730168/000173016821000153/avgo-20211031.htm",
        "2986d4b51473292fbd7a33ecf476394509d208cb7b38de5cd04e6aa150435f13",
        "9a5a2fe790f6cd857dc59828a5db51e23deafc9b4e6ad3383d03b129d4807614",
    ],
    "low": [
        "60667/000006066721000026/low-20210129.htm",
        "4ea4046aee44b7447dae5be232dd52dc9aca37c7ec0a0802112f5ca1ae0e979d",
        "1a7e36b89d5688a9502485e2c858b0fcc4f2d7fe3cd08ef7db58ccdb8999b8f3",
    ],
    "visa": [
        "1403161/000140316121000060/v-20210930.htm",
        "5fe41c361b1851809b3266f08ce9ac1035a2e23d80e4511aeafa98bdae10452c",
        "468835cafc85716a9f3e895e2adb688fb914faa50e26c0a6d9efb93a5103a7f2",
    ],
    "smci": [
        "1375365/000137536521000060/smci-20210630.htm",
        "f549550bb9eb04d3fb97d2cc4f4c581be724dbfd8ea8bd9000c6aaaf053c5c04",
        "e05f984743ccd36894a8512ae18c1bdc9b32f923505678c913525bfb3cf291e5",
    ],
    "twlo": [
        "1447669/000144766922000049/twlo-20211231.htm",
        "62a7d5f49be768080f3322819a01d6c8b23940de12ce732f831120f33394c820",
        "36fe9142d267995351e0ca2a5160fe8f8902b8e7851fc3b1337d034c0bedf784",
    ],
    "pltr": [
        "1321655/000119312522050913/d273589d10k.htm",
        "1dac3fb748b0304874e1bae650ffece268bb5c8bb5b4e271ee3c16949d8b4e4b",
        "cf4d316ce35f09a0b56d7911bf5cdef71416ef4b0c82c797b5c5be3845d5d4e9",
    ],
    "nvax": [
        "1000694/000100069422000004/nvax-20211231.htm",
        "fdcdc54b35dfbd664da6c9c818b7768fc7ac7132bdfaef36af5db7d7d1ce6821",
        "54b3de9baf2a37e05a3ecc9ae3ac86739d66dd0c4cd60ee7dfed4a9e1e0437a1",
    ],
}

LOCK = {
    "alder": "fe1b4e7d101aac1b1188dcf5759d330029ae3b37ac522c345bcfddba06b35a4a",
    "cedar": "cea6ff8901487da66ac6f6d1742fddf4e57e0145beb1174cba4d7684f4a127ba",
}

BOOK_LOCK = "8c2fc9e400ea73e93441b5b7869c0576e4605f120f1a5bb90314c4c7fecf0815"


def book_reference(source):
    digest = sha256()
    counts = Counter()
    for key, (_, unit, pin) in manifest().items():
        book = source / (key + ".xlsx")
        if sha256(book.read_bytes()).hexdigest() != pin:
            raise ValueError("Workbook digest changed")
        facts, repeated = addresses.occurrences(book, unit)
        counts.update(
            books=1,
            eligible=int(bool(facts)),
            occurrences=len(facts),
            repeated=sum(f[:2] in repeated for f in facts.values()),
        )
        for addr, (label, date, at, value) in sorted(facts.items()):
            row = json.dumps(
                [key, *addr, label, date.isoformat(), at, str(value)], separators=(",", ":")
            )
            digest.update(row.encode() + b"\n")
    return dict(counts, input_key=digest.hexdigest())


def manifest(_earlier=False):
    return {
        key: (group, primary.WORKBOOK_UNIT[SCALE[group]], INPUTS[key][2])
        for group, keys in GROUPS.items()
        for key in keys
    }


def register(group):
    primary.LOCK.update(LOCK)
    primary.GROUPS.update(GROUPS)
    primary.INPUTS.update(INPUTS)
    primary.SCALE = SCALE[group]
    primary.norm = peer.norm = visible


def prepare(source, work):
    folder = work / "books/input"
    folder.mkdir(parents=True)
    for group, keys in GROUPS.items():
        register(group)
        primary.prepare(source, work / group, keys)
        primary.checked(work / group, group)
        for key in keys:
            name = key + ".xlsx"
            copyfile(source / name, folder / name)
    facts = book_reference(folder)
    if facts["input_key"] != BOOK_LOCK:
        raise ValueError("Changed workbook reference")
    print(json.dumps(facts))


def parse(work, app, pdfium):
    before = sha256(app.read_bytes()).hexdigest()
    for group in [*GROUPS, "books"]:
        folder = work / group
        if group in GROUPS:
            register(group)
            primary.checked(folder, group)
        flags = ["--link-labels", "--jobs", "1"] if group in GROUPS else ["--jobs", "4"]
        with (folder / "parse.log").open("xb") as out:
            subprocess.run(
                [
                    app,
                    "--library",
                    folder / "lib",
                    "parse",
                    folder / "input",
                    "--pdfium",
                    pdfium,
                    "--words",
                    "--furniture",
                    *flags,
                    "--create-output",
                    "-o",
                    folder / "raw",
                    "--json",
                ],
                check=True,
                stdout=out,
                stderr=subprocess.STDOUT,
                timeout=600,
            )
    if sha256(app.read_bytes()).hexdigest() != before:
        raise ValueError("Parser changed")
    (work / "parser.sha256").write_text(before + "\n")


def score(args):
    work = args.work
    readers = {"first": args.first, "second": args.second}

    def pins():
        return {k: sha256(v.read_bytes()).hexdigest() for k, v in readers.items()}

    before = pins()
    if (work / "parser.sha256").read_text().strip() != before["first"]:
        raise ValueError("Use first reader for shared layouts")
    groups = {}
    for group in GROUPS:
        register(group)
        settings = SimpleNamespace(**vars(args), group=group, app=args.first, reader=args.second)
        results = groups[group] = {"pair": pair.compare(settings)}
        # Inject the new manifest in the previous trial's registries only.
        cohort = SimpleNamespace(GROUPS=GROUPS, register=lambda g=group: register(g))
        with patch.dict(joint.GROUPS, {group: cohort}):
            results["joint"] = joint.group_result(group, work, readers)
        with patch.object(blind, "fresh", cohort), tempfile.TemporaryDirectory(dir=work) as tmp:
            results["stripped"] = blind.run(settings, Path(tmp))
    with patch.object(books, "files", manifest), patch.object(addresses, "files", manifest):
        unique = books.audit(work / "books", readers)
        strict = addresses.audit(work / "books", False, readers)
    for tag in readers:
        if strict["pooled"][tag]["eligible"] != unique["all"]["coverage"]["numeric_occurrences"]:
            raise ValueError("Workbook selection disagrees")
    if before != pins():
        raise ValueError("Reader changed")
    return {"binaries": before, "html": groups, "workbook_keys": unique, "workbook_cells": strict}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    commands = cli.add_subparsers(dest="command", required=True)
    commands.add_parser("sources")
    commands.add_parser("prepare").add_argument("--source", type=Path, required=True)
    parsing = commands.add_parser("parse")
    scoring = commands.add_parser("score")
    for p in [parsing, scoring]:
        p.add_argument("--first", type=Path, required=True)
        p.add_argument("--pdfium", type=Path, required=True)
    scoring.add_argument("--second", type=Path, required=True)
    scoring.add_argument("--peer", type=Path, required=True)
    args = cli.parse_args()
    args.work = Path.cwd()
    if args.command == "sources":
        for key, (relative, html, book) in INPUTS.items():
            url = primary.BASE + relative
            print(key + ".html", html, url)
            print(key + ".xlsx", book, url.rsplit("/", 1)[0] + "/Financial_Report.xlsx")
    elif args.command == "prepare":
        prepare(args.source, args.work)
    elif args.command == "parse":
        parse(args.work, args.first, args.pdfium)
    else:
        print(json.dumps(score(args), indent=2))


if __name__ == "__main__":
    main()
