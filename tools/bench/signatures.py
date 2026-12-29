#!/usr/bin/env python3
"""Check the reading of digital signatures on signed PDF files at hand.

    signatures.py make  FOLDER OUT     changed copies of the signed files in FOLDER
    signatures.py check OUT RESULTS    RESULTS holds the JSON of `parse OUT -o RESULTS --json`

Of each file whose signatures hold by the program `pdfsig` (poppler) three
copies are made: `same` as it is, `byte` with one byte of the signed part
changed, and `page` with a sentence added to a page after signing, as an
editor does that saves the change at the end of the file. Needs pypdf 5 or later.
"""
import io, json, os, random, re, subprocess, sys

import pypdf
from pypdf.generic import ArrayObject, DecodedStreamObject, DictionaryObject, NameObject


def judged(path):
    done = subprocess.run(["pdfsig", "-nocert", path], capture_output=True, timeout=60)
    text = done.stdout.decode("utf-8", "replace")
    return re.findall(r"Signature Validation: (.*)", text), "- Total document signed" in text


def byte(data, seed):
    """Change a decimal digit of the first signed part, or any byte where it has none."""
    first = min(int(m) for m in re.findall(rb"/ByteRange\s*\[\s*0\s+(\d+)", data))
    spots = [m.start(1) for m in re.finditer(rb"[0-9]\.(\d)", data[:first])] or list(range(20, first))
    at = random.Random(seed).choice(spots)
    new = b"%d" % ((data[at] - 47) % 10) if data[at : at + 1].isdigit() else bytes([data[at] ^ 1])
    return data[:at] + new + data[at + 1 :]


def page(data, seed):
    writer = pypdf.PdfWriter(io.BytesIO(data), incremental=True)
    index = random.Random(seed).randrange(len(writer.pages))
    sheet = writer.pages[index]
    x, y = float(sheet.mediabox.left) + 60, float(sheet.mediabox.bottom) + 60
    more = DecodedStreamObject()
    more.set_data(b"q BT /Added 11 Tf 0 g 1 0 0 1 %d %d Tm (The price is 900.00.) Tj ET Q" % (x, y))
    font = DictionaryObject({NameObject("/Type"): NameObject("/Font"), NameObject("/Subtype"): NameObject("/Type1"),
                             NameObject("/BaseFont"): NameObject("/Helvetica")})
    contents = sheet.get("/Contents")
    old = contents.get_object() if contents is not None else ArrayObject()
    old = list(old) if isinstance(old, ArrayObject) else [contents]
    sheet[NameObject("/Contents")] = ArrayObject([*old, writer._add_object(more)])
    resources = DictionaryObject(sheet["/Resources"].get_object() if "/Resources" in sheet else {})
    fonts = DictionaryObject(resources["/Font"].get_object() if "/Font" in resources else {})
    fonts[NameObject("/Added")] = writer._add_object(font)
    resources[NameObject("/Font")] = fonts
    sheet[NameObject("/Resources")] = resources
    out = io.BytesIO()
    writer.write(out)
    out = out.getvalue()
    assert out.startswith(data)
    return out, index + 1


def make(folder, out):
    os.makedirs(out, exist_ok=True)
    listed = {}
    for name in sorted(os.listdir(folder)):
        if not name.endswith(".pdf"):
            continue
        with open(os.path.join(folder, name), "rb") as file:
            data = file.read()
        states, whole = judged(os.path.join(folder, name))
        stem = name[:-4]
        listed[stem] = {"states": states, "whole": whole}
        copies = {"same": data}
        if states and all(state == "Signature is Valid." for state in states):
            copies["byte"] = byte(data, stem)
            try:
                copies["page"], listed[stem]["page"] = page(data, stem)
            except Exception as error:
                print(name, "no page copy:", type(error).__name__, str(error)[:80])
        for kind, copy in copies.items():
            with open(os.path.join(out, f"{stem}.{kind}.pdf"), "wb") as file:
                file.write(copy)
    with open(os.path.join(out, "expected.json"), "w") as file:
        json.dump(listed, file, indent=1)


def check(out, results):
    with open(os.path.join(out, "expected.json")) as file:
        listed = json.load(file)
    count = {}
    def add(what, right, stem, told):
        count.setdefault(what, [0, 0])
        count[what][0] += right
        count[what][1] += 1
        if not right:
            print("  ", what, stem, told)
    for stem, known in listed.items():
        found = {}
        for kind in ("same", "byte", "page"):
            for path in (os.path.join(results, f"{stem}.{kind}.layout.json"),):
                if os.path.exists(path):
                    with open(path) as file:
                        found[kind] = json.load(file)["document"].get("signatures", [])
        want = {"Signature is Valid.": "intact", "Digest Mismatch.": "broken"}
        if "same" in found:
            got = [s["state"] for s in found["same"]]
            told = [want.get(state, "unchecked") for state in known["states"]]
            add("same state as pdfsig", sorted(got) == sorted(told), stem, f"{got} pdfsig {told}")
            add("whole file as pdfsig", any(not s["added"] for s in found["same"]) == known["whole"], stem, known["whole"])
        if "byte" in found:
            add("changed byte found", any(s["state"] == "broken" for s in found["byte"]), stem, found["byte"])
        if "page" in found and "page" in known:
            last = found["page"][-1] if found["page"] else {"changed": [], "state": None}
            pages = [c["page"] for c in last.get("changed", []) if c["text"]]
            add("changed page found", known["page"] in pages, stem, f"want {known['page']} got {pages}")
            add("signature still intact", last["state"] == "intact", stem, last["state"])
    for what, (right, all_) in count.items():
        print(f"{what}: {right} of {all_}")


if __name__ == "__main__":
    {"make": make, "check": check}[sys.argv[1]](*sys.argv[2:4])
