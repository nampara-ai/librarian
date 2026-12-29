# One invoice, two meanings for EUR 1,800

LBR-28-02B | Ledger | 28 December 2026 | Independent source examination

Base `origin/main` at `3dd35f6621cbb13ca74b37a3f2d6445309885e4c`. Branch `codex/ledger-hybrid-invoice-20261228`. Scope is one municipal purchase. This is a source test. Librarian performance remains unmeasured.

**Keep the printed gross total, XML gross total and XML payable as three observations.** Page 1 has a single `Total TTC` of `1 800,00 €`. The invoice XML has two sibling elements, `GrandTotalAmount` and `DuePayableAmount`, each `1800` in EUR. A reader can point to the payable element for the printed gross, pass every total check here and leave the gross element unaccounted for. The heading and XML leaf name settle the role. The paper supplies no separate payable label. Neither representation establishes the outstanding balance today.

Check the file identity and issue date independently. The first of two identically named associated files contains logging configuration. The printed and structured issue dates differ by three days.

## Source and reuse boundary

I searched public procurement disclosures and open accounting portals for original commercial PDFs, then checked the publishing authority, terms and PDF catalogs. I excluded software fixtures and portals whose code licenses left supplier records uncovered. A search for French municipal invoice releases on Ma Dada led to [Martigues' reply of 7 December 2026](https://madada.fr/request/services_meteorologiques_pour_la_3#incoming-17836). The legal department supplied 14 attachments in response to a request for meteorological service records. Its [cover letter](https://madada.fr/request/services_meteorologiques_pour_la_3/response/17836/attach/16/0692.pdf) identifies invoices and purchasing documents.

I retrieved the [July 2025 invoice](https://madada.fr/request/services_meteorologiques_pour_la_3/response/17836/attach/11/2025%20juillet%20FACTURE.pdf) directly on 28 December 2026, Eastern time. A second download with `?cookie_passthrough=1` matched byte for byte. The [companion municipal order](https://madada.fr/request/services_meteorologiques_pour_la_3/response/17836/attach/10/2025%20juillet%20BON%20DE%20COMMANDE.pdf) has the same order key, municipality, annual weather service interval, EUR 1,500 net and EUR 300 VAT. Check order page 1 at (481,16,562,31), (25,376,570,400) and (56,588,555,628). Its SHA-256 is `d9cdd9a827bb71ac8bd557930a1abd4a6994fd8121a7f937e6471b4bfef4995b`. This supports commercial origin. The examined PDF is the deposited file. Its history before disclosure and actual settlement remain unverified.

I admitted the public procurement facts for open technical reuse under [French CRPA L321-1 and L321-2](https://www.legifrance.gouv.fr/codes/id/LEGISCTA000032256665/) and [L322-1 and L322-2](https://www.legifrance.gouv.fr/codes/id/LEGIARTI000033219056). Preserve the information and meaning, attribute the source and latest known date, protect personal data and respect protected information and third-party rights. See [CADA on Ma Dada](https://www.cada.fr/202103227), [CNIL/CADA guidance §3.3](https://www.cnil.fr/sites/default/files/atoms/files/guide_open_data.pdf#page=18) on free release without an express license and [CADA on invoice prices](https://www.data.gouv.fr/explore/cada/202307105). The price shown here is the entire single service commitment, quantity one. Detailed supplier price schedules fall outside this reading. The statutory basis covers the factual use here. A general license to redistribute the PDF, artwork, embedded files or contact data remains unestablished.

## Evidence order

I inventoried attachment references before reading payload values. I inspected rendered page regions, checked financial text and positions, froze the first six columns of [correspondence.csv](correspondence.csv) as A01 through A21 and hashed them. I then extracted both streams. A separate XML reader received only the stream paths and recorded B01 through B33. I also parsed the streams locally, checked B and joined the readings. Identity cross-checks below followed the seal.

The CSV has 21 printed observations, 33 structured or container observations, nine paired rows and 45 rows overall. Each ID occurs once. Blank partner columns mean no assigned counterpart. `empty_xml` records an existing empty field. `visible_text` retains punctuation and precision. A vertical bar denotes a line break. Boxes are x0,y0,x1,y1 in displayed PDF points from top left. Page 1 of 1 is 612 by 792 points, unrotated, with no printed folio. Boxes include relevant headings where practicable.

Recover each seal by sorting nonempty IDs separately. For A take `visible_id` through `state`. For B take `stream` through `note` in xml_id order. Include the column names. Use Python csv.writer with tab delimiter, minimum quoting, double-quote escaping, LF after each row and UTF-8 without BOM.

| Reading | SHA-256 |
| --- | --- |
| A | `4d2af78ddcd507741f8b7732bfa255490831600368cca7a776277c99d5bec916` |
| B | `59bfb86e4a2abda952e3adb2c257c744fa0babbe3014fa834126d0cd473a1610` |

## Reconciliation

**Identity.** The printed invoice key equals the XML document ID exactly. The buyer town agrees. The XML buyer organization ID matches the order's identifier by OCR. The supplier's two printed name tokens (68,112,252,129) match the last two XML name tokens. The printed `Siret` field (68,229,165,245) has nine digits equal to the first nine of the XML seller's fourteen. [INSEE](https://www.insee.fr/fr/metadonnees/definition/c1841) identifies those nine as the legal unit portion of a Siret. The page cannot confirm the establishment suffix. Seller postal information also differs. Keep that distinction for entity resolution.

**Dates.** A03 reads 4 July 2025. B07 reads 7 July 2025 assuming YYYYMMDD. PDF and attachment metadata show 7 July 2025 at 09:10:59 +02:00 for creation and modification. That day also starts the printed service interval ending 7 July 2026. These coincidences leave the cause open. B27 gives 6 August 2025, 30 days from B07 and 33 from A03. Neither XML date has a format attribute. The page mentions both 30 days at month end and payment upon receipt. Retain both terms and flag the issue date for review. The contractual due rule remains unresolved.

**Rows.** The page has one priced row at (68,314,551,344). A06 to A10 describe one weather partnership. Per contract is inferred from quantity one and the description. A11 carries a purchase order reference and four blank cells. Its XML order reference is empty. XML supplies zero trade line items. The [MINIMUM profile](https://fnfe-mpe.org/factur-x/factur-x_en/) covers header information. Record structured line coverage as unavailable. Preserve the entire printed line. Its identifier, unit code, separate price basis, VAT category code and line gross are unstated.

**Settlement.** The printed unit price, extension and net subtotal all normalize to EUR 1500. The € signs support EUR on the page. The subtotal is the best proxy for B29, the document tax basis, given one supply, one rate and exact tax. The two printed 20% occurrences describe the row and tax summary. XML supplies the ratio through EUR 300 / 1500. No explicit rate or breakdown appears there. A14 maps to B30 and A16 to B31. B32 stands alone. Decimal comparison gives zero residual after removing grouping spaces and parsing decimal commas. XML uses integer spellings. No rounding difference appears.

A15 is blank. A18 expressly excludes an early-payment discount. No applied charge, prepayment or rounding field establishes an adjustment. The 15% late rate and EUR 40 fee are contingent. They stay outside ordinary tax and charges. Preserve absent, blank and explicit terms separately.

## Tests on the same readings

I enumerated every choice of one printed EUR 1500 source (A08, A10, A12) for B29 and one XML EUR 1800 target (B31, B32) for A16, holding A14 to B30 fixed. All six pass value, currency and net plus tax. Requiring document scope and the gross label leaves A12 to B29 by inference and A16 to B31 directly. The minimum failing example is the single substitution B32 for B31. A value-only deduplicator would also discard one legitimate XML role.

I then varied the inventory of extracted line extensions in memory. The PDF and embedded payload stayed fixed. Residuals are EUR, with no inferred adjustments.

| A10 occurrences counted | Printed net + tax less gross | XML basis + tax less gross | Extensions less printed net |
| --- | ---: | ---: | ---: |
| 1, as printed | 0 | 0 | 0 |
| 0, omitted | 0 | 0 | -1500 |
| 2, duplicated | 0 | 0 | +1500 |

For Librarian, retain source digest, attachment reference, schema path or page box, row, role, currency and raw precision. Reconcile line inventory separately, accounting for evidenced discounts, charges and rounding. An empty structured line list leaves that test open. Tie each counted extension to a distinct physical row. Check for orphan roles even when every value agrees. The two perturbations test those checks on one invoice. They give no population error rate.

## Reproduction outside Git

I used curl 8.14.1, Python 3.12.16, PyMuPDF 1.26.6, pypdf 6.21.4, lxml 6.1.1, Poppler 25.03.0 and Tesseract 5.5.0 (English, page segmentation 6 on the scanned order). Use a new temporary directory. The PDF hash covers all 158264 response bytes. Stream hashes cover the complete embedded file bytes, before XML parsing or text conversion. Both raw and decoded bytes agree for these unfiltered streams.

```sh
set -eu
umask 077
cd "$(mktemp -d)"
curl -fsSL 'https://madada.fr/request/services_meteorologiques_pour_la_3/response/17836/attach/11/2025%20juillet%20FACTURE.pdf' -o original.pdf
echo '2289750c2a9ffadc9d388a17fcb71288cf4cda528693292400559dd146df98aa  original.pdf' | sha256sum -c -
pdfdetach -list original.pdf
pdfdetach -save 1 -o named.bin original.pdf
python - <<'PY'
import fitz, hashlib, pathlib, pypdf
from lxml import etree as E
d = fitz.open("original.pdf")
root = pypdf.PdfReader("original.pdf").trailer["/Root"]
for ref in root["/AF"]:
    spec = ref.get_object()
    stream = spec["/EF"]["/F"]
    n = stream.indirect_reference.idnum
    b = stream.get_data()
    assert spec["/EF"]["/UF"].indirect_reference.idnum == n
    assert b == d.xref_stream(n) == d.xref_stream_raw(n)
    x = E.fromstring(b, E.XMLParser(resolve_entities=False, load_dtd=False, no_network=True))
    print(ref.idnum, spec["/F"], spec["/AFRelationship"], n, len(b),
          hashlib.sha256(b).hexdigest(), x.tag)
    if n == 76:
        assert b == pathlib.Path("named.bin").read_bytes() == d.embfile_get("factur-x.xml")
        print(x.xpath("count(//ram:IncludedSupplyChainTradeLineItem)", namespaces=x.nsmap))
        for a in x.xpath("//ram:SpecifiedTradeSettlementHeaderMonetarySummation/*", namespaces=x.nsmap):
            print(E.QName(a).localname, a.text, dict(a.attrib))
PY
```

PDF 1.7. Catalog object 1 has `/AF [7 0 R 8 0 R]`. Both file specs name `factur-x.xml` in F and UF. Catalog Names 6, EmbeddedFiles 15 points only to 8. Poppler lists one file. PyMuPDF name lookup and Poppler select 76.

| Spec / EF / stream | Relationship and subtype | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| 7 / 16 / 75 | Both empty PDF names, XML root configuration | 1426 | `98a95562cec2d4d289e58fe7ab45c046f643082243c11fbc9ed776099e367c46` |
| 8 / 17 / 76 | /Data, text/xml, CII | 5497 | `30dd76b55e41997e5d32de12009e60257dab385007022fc2ccc8aed625d101ed` |

Use the union of the associated files and name tree. Deduplicate references to the same stream. Verify the root QName, guideline and document key before admitting a payload. A first-match filename search of the associated files would select 75.

XMP declares PDF/A-3U, Factur-X 1.0, INVOICE, MINIMUM. Stream 76 declares `urn:factur-x.eu:1p0:minimum`, process A1, [document code 380](https://docs.peppol.eu/poacc/billing/3.0/codelist/UNCL1001-inv/) and [payment code 30](https://docs.peppol.eu/poacc/billing/3.0/codelist/UNCL4461/) for credit transfer. CSV paths use the source prefix bindings. Under `urn:un:unece:uncefact:data:standard:` the suffixes are `CrossIndustryInvoice:100` (rsm), `ReusableAggregateBusinessInformationEntity:100` (ram), `UnqualifiedDataType:100` (udt) and `QualifiedDataType:100` (qdt). B20 supplies EUR for all four amount nodes. None has a currency attribute. These are declarations and measured contents. Exact schema patch level, XML conformance and PDF/A validity remain unchecked.
