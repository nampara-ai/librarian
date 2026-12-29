"""Fill a schema from photographed receipts (photos_get.py) and score every field.

The photos are divided into halves by a hash of the seller, so that no seller is in
both. The annotations are used as they are, although some do not agree with the paper.
Of the held-out half read only the totals.
usage: photos.py REPORTS [dev|hold] [show]
REPORTS is the output folder of
  librarian extract data/photos/img --schema photos_schema.json -o REPORTS"""
import difflib
import hashlib
import json
import re
import sys
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path

FIELDS = {
    "vendor_name": "company",
    "vendor_address": "address",
    "vendor_tax_id": "nif_seller",
    "customer_tax_id": "nif_buyer",
    "invoice_number": "invoice_number",
    "invoice_date": "date",
    "tax": "iva_amount",
    "total": "total",
}


def plain(value):
    text = unicodedata.normalize("NFKD", str(value or "").lower())
    return re.sub(r"[^a-z0-9]", "", text.encode("ascii", "ignore").decode())


def amount(print_):
    text = re.sub(r"[^0-9.,-]", "", str(print_))
    parts = re.fullmatch(r"(-?)([\d.,]*?)[.,](\d{1,2})", text)
    if parts:
        whole = re.sub(r"\D", "", parts[2]) or "0"
        return float(f"{parts[1]}{whole}.{parts[3]}")
    digits = re.sub(r"[.,]", "", text)
    return float(digits) if digits.strip("-") else None


def day(print_):
    text = str(print_).strip()
    if found := re.match(r"(\d{4})[-/. ](\d{1,2})[-/. ](\d{1,2})", text):
        return f"{found[1]}-{int(found[2]):02}-{int(found[3]):02}"
    if found := re.match(r"(\d{1,2})[-/. ](\d{1,2})[-/. ](\d{2,4})", text):
        year = found[3] if len(found[3]) == 4 else "20" + found[3]
        return f"{year}-{int(found[2]):02}-{int(found[1]):02}"
    return text


def right(field, true, given, brand=False):
    if field in ("tax", "total"):
        value = amount(true)
        number = isinstance(given, (int, float))
        return value is not None and number and abs(abs(value) - abs(given)) < 0.006
    if field == "invoice_date":
        return day(true) == str(given)
    a, b = plain(true), plain(given)
    if field.endswith("tax_id"):
        return a.removeprefix("pt") == b.removeprefix("pt")
    # The brand for the firm, or the firm for the brand.
    if brand and min(len(a), len(b)) >= 5 and (a in b or b in a):
        return True
    if field in ("vendor_name", "vendor_address"):
        least = 0.85 if field == "vendor_name" else 0.8
        return bool(b) and difflib.SequenceMatcher(None, a, b).ratio() >= least
    return a == b


def main():
    reports = Path(sys.argv[1])
    half = sys.argv[2] if len(sys.argv) > 2 else "dev"
    show = len(sys.argv) > 3 and half == "dev"
    count, sure = defaultdict(Counter), defaultdict(Counter)
    papers = whole = lost = 0
    for file in sorted(Path("data/photos/ann").glob("*.txt")):
        true = json.loads(file.read_text(encoding="utf-8-sig"))
        number = re.sub(r"\D", "", true.get("nif_seller") or "")
        seller = number or plain(true.get("company")) or file.stem
        held = hashlib.sha256(seller.encode()).digest()[0] % 2
        if held != (half == "hold"):
            continue
        found = sorted(reports.glob(file.stem + ".*json"))
        if not found:
            lost += 1
            continue
        report = json.loads(found[0].read_text())
        belief = {f["path"][1:]: f["confidence"] for f in report["fields"] if f["status"] == "found"}
        papers, good = papers + 1, True
        for field, name in FIELDS.items():
            value, given = (true.get(name) or "").strip(), report["data"].get(field)
            if not value:
                state = "blank" if given is None else "invented"
            elif given is None:
                state = "empty"
            else:
                state = "right" if right(field, value, given) else "wrong"
            count[field][state] += 1
            brand = state == "wrong" and field == "vendor_name" and right(field, value, given, True)
            count[field]["brand"] += brand
            if field != "vendor_address":
                good &= state in ("right", "blank")
            if given is not None:
                sure[min(int(belief.get(field, 0) * 10), 9)][state == "right"] += 1
            if show and state in ("wrong", "empty", "invented"):
                print(f"{file.stem} {field:16} {state:9} true {value!r:.44} given {given!r:.44}")
        whole += good
    print(f"{half} {papers} papers, all but the address right in {whole}; not read {lost}")
    for field in FIELDS:
        c = count[field]
        total = c["right"] + c["wrong"] + c["empty"]
        print(
            f"  {field:16} right {c['right']:3} of {total:3} = {100 * c['right'] / max(1, total):5.1f}%"
            f"  wrong {c['wrong']:3} empty {c['empty']:3}"
            f" | nothing printed: left empty {c['blank']}, invented {c['invented']}"
            + (f" | brand or firm {c['right'] + c['brand']}" if field == "vendor_name" else "")
        )
    bands = sorted(sure.items(), reverse=True)
    print("  right by confidence", {b / 10: f"{x[True]}/{x[True] + x[False]}" for b, x in bands})


if __name__ == "__main__":
    main()
