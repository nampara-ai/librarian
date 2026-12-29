#!/usr/bin/env python3
"""Checks the comparison of invoice data with the printed page.

invoices.py make XML_FOLDER OUT   prints each CII file as an invoice in one of five
                                  national formats and three layouts, right, with
                                  additional amounts, and with one value changed, and
                                  attaches the file. Needs pypdf and node with playwright
invoices.py check OUT RESULTS     counts the findings in the layout JSON of the parser

The XML files stay outside the repository. The 250 pairs used for the log are in the
folder tests/fixtures/oracle of the crate factur-x 0.3.1 (Apache-2.0).
"""
import collections, copy, html, json, os, random, subprocess, sys
import xml.etree.ElementTree as ET
from pathlib import Path

MONTHS = {
    "de": "Januar Februar März April Mai Juni Juli August September Oktober November Dezember",
    "fr": "janvier février mars avril mai juin juillet août septembre octobre novembre décembre",
    "en": "January February March April May June July August September October November December",
    "es": "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre",
}
MONTHS["ch"] = MONTHS["de"]
MARKS = {"de": (".", ","), "fr": ("\u202f", ","), "en": (",", "."), "es": (".", ","), "ch": ("’", ".")}
WORDS = {
    "de": "Rechnung Nr.|Datum|Fällig am|Pos.|Bezeichnung|Menge|Einzelpreis|MwSt.|Betrag|Zwischensumme|Rabatt|Zuschlag|Summe netto|Gesamtbetrag|Bereits gezahlt|Rundung|Zahlbetrag",
    "fr": "Facture n°|Date|Échéance|N°|Désignation|Qté|Prix unitaire|TVA|Montant|Sous-total|Remise|Frais|Total HT|Total TTC|Acompte|Arrondi|Net à payer",
    "en": "Invoice no.|Date|Due date|No.|Description|Qty|Unit price|VAT|Amount|Subtotal|Discount|Charges|Net total|Total|Prepaid|Rounding|Amount due",
    "es": "Factura n.º|Fecha|Vencimiento|N.º|Descripción|Cant.|Precio|IVA|Importe|Subtotal|Descuento|Cargos|Base imponible|Total factura|Anticipo|Redondeo|Total a pagar",
    "ch": "Rechnung Nr.|Datum|Zahlbar bis|Pos.|Bezeichnung|Menge|Preis|MWST|Betrag|Zwischentotal|Rabatt|Zuschlag|Total netto|Total|Anzahlung|Rundung|Zu bezahlen",
}
STYLES = [
    ("Liberation Sans", "table{width:100%;border-collapse:collapse}td,th{border:1px solid #888;padding:3px}"),
    ("Liberation Serif", "table{width:100%}th{background:#ddd;text-align:left}td{border-bottom:1px solid #ccc}"),
    ("DejaVu Sans", "table{width:100%}td,th{padding:2px 6px}"),
]
SUMS = ["LineTotalAmount", "AllowanceTotalAmount", "ChargeTotalAmount", "TaxBasisTotalAmount", "TaxTotalAmount",
        "GrandTotalAmount", "TotalPrepaidAmount", "RoundingAmount", "DuePayableAmount"]
PRINT = """const {chromium}=require('playwright'),fs=require('fs');(async()=>{const o=process.argv[2];
const b=await chromium.launch(),p=await b.newPage();for(const f of fs.readdirSync(o+'/html')){
await p.goto('file://'+require('path').resolve(o,'html',f));
await p.pdf({path:o+'/print/'+f.replace('.html','.pdf'),preferCSSPageSize:true})}await b.close()})()"""


def load(path):
    """The values of a CII file, read without the program under test."""
    root = ET.parse(path).getroot()
    for node in root.iter():
        node.tag = node.tag.split("}")[-1]
    trade = root.find("SupplyChainTradeTransaction")
    settled = trade.find("ApplicableHeaderTradeSettlement")
    total = settled.find("SpecifiedTradeSettlementHeaderMonetarySummation")
    currency = settled.findtext("InvoiceCurrencyCode")
    day = lambda node, path: (lambda t: t and f"{t[:4]}-{t[4:6]}-{t[6:]}")(node.findtext(path))
    sums = {name: total.findtext(name) for name in SUMS}
    taxes = [t.text for t in total.findall("TaxTotalAmount") if t.get("currencyID") in (None, currency)]
    sums["TaxTotalAmount"] = taxes[0] if taxes else None
    lines = []
    for line in trade.findall("IncludedSupplyChainTradeLineItem"):
        lines.append(dict(
            number=line.findtext("AssociatedDocumentLineDocument/LineID"),
            name=line.findtext("SpecifiedTradeProduct/Name"),
            price=line.findtext("SpecifiedLineTradeAgreement/NetPriceProductTradePrice/ChargeAmount"),
            quantity=line.findtext("SpecifiedLineTradeDelivery/BilledQuantity"),
            rate=line.findtext("SpecifiedLineTradeSettlement/ApplicableTradeTax/RateApplicablePercent"),
            amount=line.findtext("SpecifiedLineTradeSettlement/SpecifiedTradeSettlementLineMonetarySummation/LineTotalAmount")))
    party = lambda kind: [n.text for n in trade.find(f"ApplicableHeaderTradeAgreement/{kind}").iter() if (n.text or "").strip()]
    return dict(number=root.findtext("ExchangedDocument/ID"), currency=currency or "",
                issued=day(root, "ExchangedDocument/IssueDateTime/DateTimeString"),
                due=day(settled, "SpecifiedTradePaymentTerms/DueDateDateTime/DateTimeString"),
                parties=[party("SellerTradeParty"), party("BuyerTradeParty")], lines=lines, sums=sums,
                accounts=[n.text for n in settled.iter("IBANID")])


def number(value, place, digits=2):
    if value is None:
        return ""
    sign, value = ("-" if value.startswith("-") else ""), value.lstrip("-")
    whole, _, part = value.partition(".")
    part = part.rstrip("0")
    part = part.ljust(digits, "0")
    group, point = MARKS[place]
    return sign + f"{int(whole):,}".replace(",", group) + (point + part if part else "")


def date(value, place, long):
    if not value:
        return ""
    year, month, day = value.split("-")
    name = MONTHS[place].split()[int(month) - 1]
    if long:
        return {"de": f"{int(day)}. {name} {year}", "ch": f"{int(day)}. {name} {year}", "fr": f"{int(day)} {name} {year}",
                "es": f"{int(day)} de {name} de {year}", "en": f"{name} {int(day)}, {year}"}[place]
    return {"de": f"{day}.{month}.{year}", "ch": f"{day}.{month}.{year}", "en": f"{month}/{day}/{year}"}.get(place, f"{day}/{month}/{year}")


def changed(value, chance):
    """Two neighbouring digits swapped, or one digit changed."""
    signs = list(value)
    digits = [at for at, sign in enumerate(signs) if sign.isdigit()]
    swaps = [(a, b) for a, b in zip(digits, digits[1:]) if signs[a] != signs[b] and not (a == digits[0] and signs[b] == "0")]
    if swaps and chance.random() < 0.6:
        a, b = chance.choice(swaps)
        signs[a], signs[b] = signs[b], signs[a]
    else:
        at = chance.choice(digits)
        signs[at] = chance.choice([d for d in "123456789" if d != signs[at]])
    return "".join(signs)


def page(data, place, style, long, more=False):
    words = [html.escape(word) for word in WORDS[place].split("|")]
    text = lambda value: html.escape(value or "")
    cell = lambda value: f"<td class=r>{value}"
    taxed = lambda line: number(f"{float(line['amount'] or 0) * (1 + float(line['rate'] or 0) / 100) + 1e-9:.2f}", place)
    rows = "".join(
        f"<tr><td>{text(line['number'])}<td>{text(line['name'])}" + cell(number(line["quantity"], place, 0)) + cell(number(line["price"], place))
        + cell(number(line["rate"], place, 0) + (" %" if line["rate"] else "")) + cell(number(line["amount"], place))
        + (cell(taxed(line)) if more else "") for line in data["lines"])
    names = words[9:13] + [words[7]] + words[13:]
    totals = "".join(f"<tr><td>{name}{cell(number(value, place) + ' ' + data['currency'])}"
                     for name, value in zip(names, data["sums"].values()) if value)
    accounts = "".join("<p>IBAN " + " ".join(a.replace(" ", "")[i:i + 4] for i in range(0, len(a.replace(" ", "")), 4)) for a in data["accounts"])
    seller, buyer = ("<p>" + "<br>".join(map(text, lines)) + "</p>" for lines in data["parties"])
    font, css = STYLES[style]
    rebate = number(f"{float(data['sums']['DuePayableAmount'] or 0) * 0.98:.2f}", place)
    return (f"<meta charset=utf8><style>@page{{size:A4;margin:18mm}}body{{font:10pt '{font}'}}.r{{text-align:right}}.t{{width:50%;margin:12px 0 0 50%}}{css}</style>"
            + (seller + buyer if style == 1 else f"<div style='display:flex;justify-content:space-between'>{seller}{buyer}</div>")
            + f"<h2>{words[0]} {text(data['number'])}</h2><p>{words[1]}: {date(data['issued'], place, long)}"
            + (f"<br>{words[2]}: {date(data['due'], place, long)}" if data["due"] else "")
            + "<table><tr>" + "".join(f"<th>{word}" for word in words[3:9] + [f"{words[8]} + {words[7]}"] * more) + rows
            + f"</table><table class=t>{totals}</table>{accounts}"
            + (f"<p>2 % Skonto: {rebate} {data['currency']}. Tel. 0711/22.33.44, Ref. 4711-08.15" if more else ""))


def make(folder, out):
    import pypdf
    for name in ("html", "print", "pdf"):
        (out / name).mkdir(parents=True, exist_ok=True)
    truth, files = {}, sorted(folder.glob("*_cii.xml"))
    for file in files:
        key, data, chance = file.stem.removesuffix("_cii"), load(file), random.Random(file.stem)
        look = (chance.choice(list(WORDS)), chance.randrange(3), chance.random() < 0.5)
        (out / f"html/{key}_right.html").write_text(page(data, *look))
        (out / f"html/{key}_more.html").write_text(page(data, *look, True))
        wrong = copy.deepcopy(data)
        # The place of each value that the program promises to compare.
        places = [(name, wrong["sums"], name) for name in SUMS if name in ("TaxBasisTotalAmount", "TaxTotalAmount", "GrandTotalAmount", "DuePayableAmount")]
        places += [("number", wrong, "number"), ("line", chance.choice(wrong["lines"]), "amount")]
        places += [("account", wrong["accounts"], 0)] * bool(wrong["accounts"])
        places = [p for p in places if p[1][p[2]] and any(c in "123456789" for c in p[1][p[2]])]
        what, holder, at = chance.choice(places)
        old = holder[at]
        holder[at] = changed(old, chance)
        truth[key] = dict(what=what, old=old, new=holder[at])
        (out / f"html/{key}_wrong.html").write_text(page(wrong, *look))
    (out / "truth.json").write_text(json.dumps(truth))
    (out / "print.js").write_text(PRINT)
    env = dict(os.environ, NODE_PATH=subprocess.run(["npm", "root", "-g"], capture_output=True, text=True).stdout.strip())
    subprocess.run(["node", out / "print.js", out], check=True, env=env)
    for file in sorted((out / "print").glob("*.pdf")):
        writer = pypdf.PdfWriter(clone_from=file)
        writer.add_attachment("factur-x.xml", (folder / f"{file.stem.rsplit('_', 1)[0]}_cii.xml").read_bytes())
        writer.write(out / "pdf" / file.name)


def check(out, results):
    count, digits = collections.Counter(), lambda text: "".join(c for c in text if c.isalnum())
    for key, change in json.loads((out / "truth.json").read_text()).items():
        for kind in ("right", "more", "wrong"):
            invoice = json.loads((results / f"{key}_{kind}.layout.json").read_text())["document"]["invoice"]
            found = " ".join(digits(text) for text in invoice.get("differences", []))
            if kind == "wrong":
                hit = digits(change["old"]) in found or digits(change["new"]) in found
                count[f"changed {change['what']}: {'reported' if hit else 'missed'}"] += 1
            else:
                count[f"{kind}: {'a finding' if found else 'no finding'}"] += 1
    for line in sorted(count.items()):
        print(*line)


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[1] not in ("make", "check"):
        sys.exit(__doc__)
    globals()[sys.argv[1]](Path(sys.argv[2]), Path(sys.argv[3]))
