#!/usr/bin/env python3
"""Make synthetic business documents with exact truth for the pointing chooser.
usage: synth.py OUT COUNT [SEED]     (needs pymupdf)
Writes OUT/NAME.pdf, OUT/NAME.schema.json and OUT/NAME.truth.json. Keys, captions, arrangement, type size, order, noise and
the share of blank and absent fields vary at random. No text, name or layout of an evaluation collection is used."""
import datetime, json, random, sys
from pathlib import Path
import pymupdf

FIRST = "Anna Boris Carla David Elena Farid Greta Hugo Irene Jonas Katya Liam Mona Nils Olga Pedro Quinn Rosa Sven Tara Umar Vera Wim Yara Zeno".split()
LAST = "Abel Brandt Castillo Dumont Eriksen Fischer Gallo Hartman Ibarra Jensen Kowalski Lindqvist Moreau Novak Okafor Pereira Quist Rossi Schmidt Tanaka Ueda Vogel Walsh Xu Young Zeller".split()
PLACE = "Ashford Brookfield Clearwater Dunmore Eastvale Fairhaven Glenwood Harborview Irvington Juniper Kingsley Lakeside Milbrook Northgate Oakridge Pinehurst".split()
TRADE = "Freight Tools Paper Dental Marine Solar Textiles Bakery Optics Timber Plumbing Software Roofing Seeds Cement".split()
FORM = ["LLC", "Inc.", "Ltd", "GmbH", "Co.", "S.A.", "Corp.", "LP"]
person = lambda r: f"{r.choice(FIRST)} {r.choice(LAST)}"
firm = lambda r: f"{r.choice(PLACE)} {r.choice(TRADE)} {r.choice(FORM)}"
street = lambda r: f"{r.randint(1, 9900)} {r.choice(PLACE)} {r.choice(['Street', 'Road', 'Ave', 'Lane', 'Blvd'])}"
digits = lambda r, n: "".join(r.choice("0123456789") for _ in range(n))
def code(r):
    return r.choice([lambda: digits(r, r.randint(4, 9)), lambda: f"{r.choice('ABCDEFGHKLMNPRST')}{digits(r, 6)}", lambda: f"{digits(r, 2)}-{digits(r, 7)}",
                     lambda: f"{r.choice(['INV', 'PO', 'SO', 'CL', 'REF'])}-{r.randint(2019, 2026)}-{digits(r, 4)}", lambda: f"{digits(r, 3)}-{digits(r, 2)}-{digits(r, 4)}"])()
def date(r):
    d = datetime.date(2015, 1, 1) + datetime.timedelta(days=r.randint(0, 4000))
    return d.strftime(r.choice(["%m/%d/%Y", "%Y-%m-%d", "%B %d, %Y", "%d %b %Y", "%m/%d/%y"]))
def money(r):
    v = round(r.choice([r.uniform(1, 90), r.uniform(100, 9000), r.uniform(1e4, 9e6)]), 2)
    return r.choice(["{:,.2f}", "${:,.2f}", "$ {:,.2f}", "{:,.0f}"]).format(v)
phone = lambda r: r.choice(["({}) {}-{}", "{}-{}-{}", "+1 {} {} {}"]).format(digits(r, 3), digits(r, 3), digits(r, 4))
email = lambda r: f"{r.choice(FIRST).lower()}.{r.choice(LAST).lower()}@{r.choice(PLACE).lower()}.example"
percent = lambda r: f"{r.uniform(0, 100):.{r.randint(0, 4)}f}%"

# role words that go in front, and (key ending, printed endings, value) that go behind
ROLES = [("customer", ["Customer", "Client", "Buyer"]), ("supplier", ["Supplier", "Vendor", "Seller"]), ("patient", ["Patient"]), ("operator", ["Operator", "Operator's"]),
         ("employee", ["Employee"]), ("insured", ["Insured", "Insured's"]), ("applicant", ["Applicant"]), ("agent", ["Agent"]), ("tenant", ["Tenant"]), ("lender", ["Lender"]), ("owner", ["Owner"])]
PARTY = [("name", ["Name", "Full Name"], person), ("company", ["Company", "Company Name", "Firm"], firm), ("address", ["Address", "Street Address", "Mailing Address"], street), ("city", ["City", "Town"], lambda r: r.choice(PLACE)),
         ("phone", ["Phone", "Telephone", "Tel.", "Phone No."], phone), ("email", ["E-mail", "Email Address", "Email"], email), ("number", ["No.", "Number", "ID", "#"], code), ("zip", ["ZIP", "Postal Code", "Zip Code"], lambda r: digits(r, 5))]
THINGS = [("invoice", ["Invoice"]), ("order", ["Order", "Purchase Order", "P.O."]), ("claim", ["Claim"]), ("policy", ["Policy"]), ("contract", ["Contract", "Agreement"]), ("permit", ["Permit"]), ("report", ["Report"]), ("shipment", ["Shipment"]), ("loan", ["Loan"]), ("well", ["Well"])]
ABOUT = [("number", ["No.", "Number", "#", "Num", "ID"], code), ("date", ["Date", "Dated"], date), ("amount", ["Amount", "Amt", "Amount ($)"], money), ("type", ["Type"], lambda r: r.choice(["Standard", "Express", "Renewal", "Original", "Amended"])), ("status", ["Status"], lambda r: r.choice(["Open", "Closed", "Pending", "Approved"]))]
ALONE = [("subtotal", ["Subtotal", "Sub-total", "Net Amount"], money), ("total_amount", ["Total", "Total Amount", "Amount Due", "Grand Total"], money), ("tax_amount", ["Tax", "VAT", "Sales Tax"], money), ("due_date", ["Due Date", "Payment Due", "Pay By"], date),
         ("effective_date", ["Effective Date", "Effective"], date), ("expiration_date", ["Expiration Date", "Expires", "Exp. Date"], date), ("payment_terms", ["Terms", "Payment Terms"], lambda r: r.choice(["Net 30", "Net 45 days", "Due on receipt"])), ("currency", ["Currency"], lambda r: r.choice(["USD", "EUR", "GBP"])),
         ("interest_rate", ["Interest Rate", "Rate"], percent), ("gross_weight", ["Gross Weight", "Gross Wt"], lambda r: f"{r.randint(10, 9000):,}"), ("net_weight", ["Net Weight", "Net Wt"], lambda r: f"{r.randint(10, 9000):,}"), ("date_of_birth", ["Date of Birth", "DOB", "Birth Date"], date), ("county", ["County"], lambda r: r.choice(PLACE)), ("depth", ["Depth", "Total Depth (ft)"], lambda r: str(r.randint(100, 9000)))]
COLUMNS = [("description", ["Description", "Item Description", "Product", "Service"], lambda r: f"{r.choice(['Steel', 'Blue', 'Heavy', 'Spare', 'Annual', 'Flexible'])} {r.choice(['bracket', 'pump', 'filter', 'licence', 'cable', 'inspection', 'valve'])}"), ("item_number", ["Item No.", "Item #", "SKU", "Part Number"], code), ("quantity", ["Qty", "Quantity", "Units"], lambda r: str(r.randint(1, 400))),
           ("unit_price", ["Unit Price", "Price", "Rate"], money), ("amount", ["Amount", "Line Total", "Ext. Amount"], money), ("date", ["Date", "Service Date"], date), ("unit", ["Unit", "UOM"], lambda r: r.choice(["EA", "BX", "KG", "HR"])), ("tax", ["Tax", "VAT %"], percent), ("status", ["Status"], lambda r: r.choice(["Shipped", "Open", "Back order"]))]
# captions that share no word with the key
OTHERWISE = {"customer_name": ["Bill To", "Sold To", "Account Holder"], "customer_company": ["Bill To", "Consignee"], "supplier_name": ["Payee", "Remit To"], "supplier_company": ["Remit To", "Issued By"],
             "patient_name": ["Person Treated"], "employee_name": ["Staff Member"], "tenant_name": ["Lessee", "Renter"], "lender_company": ["Creditor", "Bank"], "owner_name": ["Proprietor", "Title Holder"], "agent_name": ["Representative", "Broker"],
             "total_amount": ["Balance Payable", "To Pay"], "subtotal": ["Before Tax"], "due_date": ["Deadline", "Settle Before"], "effective_date": ["In Force From", "Commencing"], "expiration_date": ["Valid Until", "Ends On"],
             "payment_terms": ["Conditions"], "interest_rate": ["APR", "Yield"], "gross_weight": ["Loaded Mass"], "date_of_birth": ["Born"], "county": ["Parish", "District"], "order_date": ["Placed On"], "report_date": ["Compiled On"], "contract_number": ["Agreement Ref."]}
REMARKS = ["(see instructions)", "(include suite or unit)", "(print or type)", "(if any)", "(in dollars)", "for the period", "as shown on record", "and title"]
MENTIONS = ["The {} must be entered as shown on the original.", "If the {} has changed, attach a statement.", "Do not leave the {} empty unless instructed.", "See page 2 for the {} and other terms.", "{} is subject to verification by this office."]
HEADS = ["GENERAL INFORMATION", "PARTIES", "DETAILS", "ACCOUNT SUMMARY", "FOR OFFICE USE ONLY", "SECTION A", "PART II", "PAYMENT", "PROPERTY"]
PROSE = "This form must be completed in full and returned to the office named above. Amounts are stated before any deduction. The date shown is the date of issue and not the date of receipt. Retain a copy for your records."
NUMERIC = {money, percent}

def pool(r):
    out = []
    for key, words in r.sample(ROLES, r.randint(1, 4)):
        head = r.choice(words)
        for end, prints, make in r.sample(PARTY, r.randint(1, 6)): out.append((f"{key}_{end}", f"{head} {r.choice(prints)}", make))
    for key, words in r.sample(THINGS, r.randint(1, 4)):
        head = r.choice(words)
        for end, prints, make in r.sample(ABOUT, r.randint(1, 4)): out.append((f"{key}_{end}", f"{head} {r.choice(prints)}", make))
    for key, prints, make in r.sample(ALONE, r.randint(2, 9)): out.append((key, r.choice(prints), make))
    r.shuffle(out)
    return out

def make(r):
    doc = pymupdf.open(); page = doc.new_page(width=612, height=792); size = r.choice([8, 9, 10, 11]); y = 50
    regular, bold = r.choice([("helv", "hebo"), ("tiro", "tibo"), ("cour", "cobo")]); capface = r.choice([bold, regular, regular]); mark = r.choice([":", ":", "", ""])
    width = lambda s, f=regular: pymupdf.get_text_length(s, f, size)
    put = lambda x, y, s, f=regular, z=None: page.insert_text((x, y), s, fontname=f, fontsize=z or size)
    put(60, y, r.choice(["STATEMENT", "INVOICE", "APPLICATION", "CERTIFICATE", "REPORT OF SERVICE"]) + " " + firm(r), bold, size + 5); y += 34
    fields = pool(r); props, truth = {}, {}; style = r.choice(["inline", "column", "below", "boxed", "mixed"]); n = 0
    numbered = r.random() < .3; remarks = r.random() < .4
    while n < len(fields) and y < 520:
        if r.random() < .25: y += 6; put(60, y, r.choice(HEADS), bold); y += size * 1.9
        across = r.choice([1, 2, 2, 3]); wide = 500 / across; how = style if style != "mixed" else r.choice(["inline", "column", "below", "boxed"]); deep = size * (1.7 if how in ("inline", "column") else 3.1)
        for c in range(across):
            if n >= len(fields): break
            key, caption, value = fields[n]; n += 1; x = 60 + c * wide; blank = r.random() < .14; printed = "" if blank else value(r); caption = r.choice(OTHERWISE[key]) if key in OTHERWISE and r.random() < .3 else caption
            caption += " " + r.choice(REMARKS) if remarks and across < 3 and r.random() < .3 else ""; shown = (f"{n}. " if numbered else "") + caption + mark
            if how in ("inline", "column"):
                gap = r.uniform(3, 7) if how == "inline" else max(width(shown, capface) + 14, wide * .46)
                at = x + (width(shown, capface) + gap if how == "inline" else gap)
                if at + width(printed) > x + wide - 3: across = 1; at = min(at, x + wide * .5) if c else at
                if at + width(printed) > x + wide - 3 and c < across - 1: printed = printed[:0]; blank = True
                put(x, y, shown, capface); printed and put(at, y, printed)
            else:
                if how == "boxed": page.draw_rect(pymupdf.Rect(x - 3, y - size * 1.1, x + wide - 4, y + size * 1.7), width=.6)
                put(x, y, shown, capface, size * r.choice([.8, 1.])); printed and put(x + r.choice([0, 0, 6]), y + size * 1.35, printed)
            if key not in props and r.random() < .85:
                number = value in NUMERIC and r.random() < .6
                props[key] = {"type": ["number" if number else "string", "null"]}
                truth[key] = None if blank else (float(printed.replace("$", "").replace(",", "").replace("%", "")) if number else printed)
            if across == 1: break
        y += deep
    if r.random() < .6:
        text = PROSE if r.random() < .3 else " ".join(m.format(r.choice(fields)[1].lower()) for m in r.sample(MENTIONS, 3))
        page.insert_textbox(pymupdf.Rect(60, y, 552, y + 46), text, fontname=regular, fontsize=size - 1); y += 52
    for key, *_ in r.sample([(f"{a}_{b[0]}",) for a, _ in ROLES for b in PARTY] + [(k,) for k, *_ in ALONE], r.randint(1, 5)):
        if key not in props and not any(key == f[0] for f in fields): props[key] = {"type": ["string", "null"]}; truth[key] = None      # asked for, not printed
    if r.random() < .65 and y < 600:
        columns = r.sample(COLUMNS, r.randint(3, 6)); columns.sort(key=lambda c: COLUMNS.index(c)); name = r.choice(["line_items", "items", "entries", "services"]); w = 492 / len(columns); y += 10
        heads = [r.choice(c[1]) for c in columns]; [put(60 + i * w, y, h, bold, size - 1) for i, h in enumerate(heads)]; rows = []
        if r.random() < .6: page.draw_line((58, y + 4), (556, y + 4), width=.6)
        for _ in range(r.randint(1, 9)):
            y += size * 1.6; row = {}
            if y > 740: break
            for i, (key, _, value) in enumerate(columns):
                printed = "" if r.random() < .06 else value(r)
                while pymupdf.get_text_length(printed, regular, size - 1) > w - 6: printed = value(r)
                put(60 + i * w, y, printed, regular, size - 1) if printed else None; row[key] = printed or None
            rows.append(row)
        keep = r.sample(columns, r.randint(2, len(columns)))
        props[name] = {"type": "array", "items": {"type": "object", "properties": {k: {"type": ["string", "null"]} for k, *_ in keep}}}
        truth[name] = [{k: row[k] for k, *_ in keep} for row in rows]
    items = list(props.items()); r.shuffle(items)
    return doc, {"type": "object", "properties": dict(items)}, truth

if __name__ == "__main__":
    out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True); r = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 7)
    for i in range(int(sys.argv[2])):
        doc, schema, truth = make(r); doc.save(out / f"s{i:05}.pdf")
        (out / f"s{i:05}.schema.json").write_text(json.dumps(schema)); (out / f"s{i:05}.truth.json").write_text(json.dumps(truth))
