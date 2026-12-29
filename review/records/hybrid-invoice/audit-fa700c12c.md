# Ledger | Invoice comparison at fa700c12c

29 December 2026. Engine `fa700c12ce825497955c08cf8876f5b8c70e3345`. Public reference `9bd3e67aafc01695bb9de2042dc65480b50313a4`. Report parent `d8454301460995ab2728dcc8e046f10b6788bc3f`.

**Separate a value match from a verified field match.** On M11 the XML issue date is 7 July 2025. The printed issue date is **4 July 2025**. Librarian points `issued` at **7 July 2025 in the service interval**. It records zero invoice differences. The printed date and the XML date must both survive as a conflict. The cause remains open.

**Shortest check.** In the reproduction output for M11, follow `document.invoice.issued.bbox` on page 1 to the word `Du` (from) and compare the date under the invoice number labeled `Le`. Then compare `document.invoice.totals.gross.bbox` and `payable.bbox`. The coordinates coincide exactly. Only the printed gross has a label there. The XML independently states an amount due of the same value.

## Run ledger

Eight public PDFs, twelve physical pages. **Eight opened, eight completed, zero unrun, zero CLI failures.** Two PDFs contain CII invoice data. Six lack embedded invoice XML and therefore supply no paired comparisons. This is a two-invoice audit. Page routing and invoice differences are separate signals.

| Files | Primary run, OCR off | Interpretation |
| --- | --- | --- |
| M11, M5 | One page each, invoice present, zero differences each | Both routes request OCR for an image. M5 also requests table confirmation. |
| M4, M9, M14 | One page each, no invoice object | M14 also has undecodable and overprinted text warnings. MuPDF emitted syntax diagnostics. I retained the published bytes. |
| M3, M8, C3 | 3, 3, 1 pages, no invoice object | Seven image-only pages yielded zero words in this mode. Successful execution leaves their text unread. |

I ran six additional invocations on the two hybrids. Attachment export reproduced both primary invoice objects and saved precisely the CII bytes. Standalone XML agreed on kind, syntax, profile, key, currency, dates, line and tax counts and all four amount values. With automatic OCR, Tesseract processed both pages and routed both for review. The two invoice objects remained identical to their OCR-off versions. The page warnings concern OCR or table quality. Neither date conflict nor role reuse appears in `invoice.differences`. All 14 invocations in the final run completed. Repeats and XML extractions add no independent invoices.

My preliminary log reader looked for a top-level invoice and assumed one JSON result per command. I discarded those summaries, read `layout.document.invoice`, parsed stdout one line at a time including exported attachments, and reran in fresh directories. I checked the resulting objects against the original layouts. All eight downloads also matched on a second retrieval.

## Scope and independence

I checked out [fa700c12c](https://github.com/nampara-ai/librarian/commit/fa700c12ce825497955c08cf8876f5b8c70e3345) detached in a separate worktree. I used [9bd3e67aa](https://github.com/nampara-ai/librarian/blob/9bd3e67aafc01695bb9de2042dc65480b50313a4/review/independent-invoice-examination/reproduce.py#L32-L44) for the original URL and digest constants. It pins one PDF, two embedded streams and, in its report, a Linux PDFium archive. I left its controlled variations and runner unused. No generated inputs, benchmark data, client files or engine edits entered this examination.

I knew the 2025 invoice from [my earlier examination](README.md). I independently reread both years' rendered financial regions and fixed the observations before opening these downloads' XML or running the engine. The new 2024 control shares the supplier, design and amounts. It tests a date distinction within one template. It offers no estimate of performance across suppliers.

* M keys refer to the attachment numbers in [Martigues' municipal release of 7 December 2026](https://madada.fr/request/services_meteorologiques_pour_la_3#incoming-17836). I took all seven PDF filenames containing FACTURE, including two bundles.
* C3 is attachment 3 in [Canet-en-Roussillon's separate public release](https://madada.fr/request/facture_dorganisation_du_feu_dar). It is an image-only invoice used for a control. Accessed 29 December 2026, Eastern time. The report omits identifying values, addresses and payment coordinates.

## Independent reading

Both one-page hybrids declare Factur-X MINIMUM, UN/CEFACT CII namespace version 100, commercial invoice code 380. Both have a matching printed and XML invoice key. Each has a single priced service, quantity 1 and 20% VAT. Each XML has zero line items and zero tax breakdown rows. This profile gives no independent XML assertion for the printed line. The discount cell is blank. The 15% penalty rate and €40 late fee are conditional. Neither belongs in current VAT or gross.

Coordinates below are page 1 displayed points from the top left, width 612 and height 792. Boxes are x0,y0,x1,y1. The exact PDF strings and XML values are preserved separately. The XML amounts sit under `SupplyChainTradeTransaction / ApplicableHeaderTradeSettlement / SpecifiedTradeSettlementHeaderMonetarySummation`. Their shared currency comes from `InvoiceCurrencyCode` in the settlement. There are no individual currency attributes.

| Paper role | Printed value on each | Independent box | XML role and literal |
| --- | --- | --- | --- |
| Unit price HT | `1 500 €` | 331,321,376,335 | No price field |
| Line total HT | `1 500,00 €` | 487,321,549,335 | No line amount |
| Total net HT | `1 500,00 €` | 492,522,549,536 | TaxBasisTotalAmount `1500`, inferred link |
| VAT | `300,00 €` | 502,550,549,565 | TaxTotalAmount `300` |
| Total TTC | `1 800,00 €` | 492,642,549,656 | GrandTotalAmount `1800` |
| Amount payable | No separately labeled amount | Absent | DuePayableAmount `1800` |

The unit, extension and document subtotal coincide because there is one unit on one line. A single taxable supply and the exact VAT support the net-to-basis inference. Neither sheet prints a separate taxable basis. Both sheets use unsigned positive euro amounts. Signed decimal comparison preserves the positive values in all six comparable observations across both pages, including the two inferred bases. Both explicit XML payables equal gross. Negative amounts, reversals, currency changes and mixed-currency pages have zero measured cases.


## Where the engine pointed

All coordinates are page 1. Returned x,y,w,h were converted to corners and rounded here. I checked the centers of the original PDF words inside each box.

| Field | M5, July 2024 | M11, July 2025 |
| --- | --- | --- |
| Printed issue, 345,129,435,144 | `Le 07/07/2024` | `Le 04/07/2025` |
| Service period, 289,260,376,287 | 7 Jul 2024 to 7 Jul 2025 | 7 Jul 2025 to 7 Jul 2026 |
| XML IssueDateTime, engine issued | 2024-07-07 | 2025-07-07 |
| Engine issue box | 363.7,133.2,433.1,142.3, correct occurrence | 307.8,263.3,374.4,271.0, service start |
| XML DueDateDateTime, engine due | 2024-08-07, no box | 2025-08-06, no box |

The two eight-digit XML dates in each file lack format attributes. I read them as YYYYMMDD. M5 repeats the issue day as the service start. M11 separates the roles. The due dates are XML-only. The sheets mention both 30 days at month end and payment on receipt. I cannot settle the applicable rule or payment status from those statements.

The four engine boxes are identical across years. Net points to 494.3,525.3,537.5,534.5, correctly selecting the document summary from three equal values. VAT points to 503.6,553.8,537.5,563.1. Gross and payable both point to 494.3,645.1,537.5,654.5. These boxes contain the digits. The adjacent euro marks establish page currency. Across eight XML amount fields there are four directly labeled matches (VAT and gross), two net-to-basis inferences and two payable aliases with no separate printed support. All eight magnitudes occur. The dual role is legitimate in the XML. The page supplies one gross occurrence per file.

**Recommended acceptance rule.** Keep the source path, page, box, caption and signed currency amount for each candidate. Resolve invoice issue, service, delivery and due dates separately. Flag differing values under the same role even when one value occurs under another caption. Permit shared locations with explicit evidence status, such as gross printed and payable stated in XML only. Retain sign and currency checks independently of arithmetic and require separate evidence for line coverage.

## Attachments and file accounting

I enumerated PDF objects in each original. M5 and M11 each have catalog `/AF [7 0 R 8 0 R]`. Both file specifications use `factur-x.xml`. The first leads to XML logging configuration in stream 75. The second leads to CII invoice data in stream 76. The embedded-files name tree points to 8. For both PDFs I compared decoded streams across pypdf 6.21.4 and PyMuPDF, then read PDFium 8066 directly with `FPDFDoc_GetAttachmentCount` and `FPDFAttachment_GetFile`. PDFium returned one stream for each hybrid with the CII digest, zero for the other six. The repeated configuration is outside the invoice population.

[Librarian's attachment loop](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-native/src/parse.rs#L1150-L1176) enumerates PDFium's attachments and keeps the first recognized invoice. The one visible entry explains the observed selection. This pair leaves behavior with multiple exposed invoices untested. A complete PDF inventory needs the catalog associations as well as the name tree.

## What the comparator establishes

The source distinguishes monetary arithmetic from printed occurrence search.

* [CII mapping](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-native/src/parse/invoice.rs#L164-L266) reads `InvoiceCurrencyCode` and maps `TaxBasisTotalAmount` to `totals.net`. [Tax selection](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-native/src/parse/invoice.rs#L360-L369) accepts the first tax amount whose currency is absent or matches the invoice. The placement search receives a scalar value. A euro glyph next to a number supplies independent page evidence in this audit. It is outside the matching key.
* [Numeric search](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-core/src/layout/invoice.rs#L145-L190) strips boundary marks and [looks up absolute magnitudes](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-core/src/layout/invoice.rs#L329-L335). [Placement](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-core/src/layout/invoice.rs#L492-L525) takes the last equal candidate independently for each total. One box can support several numeric hits. No caption test or exclusive assignment separates gross from payable. [The reverse check](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-core/src/layout/invoice.rs#L538-L595) uses known magnitudes, including numeric XML content. Repetition alone creates no extra obligation in that check.
* [Date search](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-core/src/layout/invoice.rs#L306-L378) tries numeric and month-name spellings. [Placement](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-core/src/layout/invoice.rs#L427-L448) attaches a hit without checking the governing caption. [Section 3.6](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/docs/PARSING_FOUNDATION.md#L546-L552) documents missing dates outside the alert set and magnitude-only amount matching. A user interpreting a coordinate as evidence of the field's role can still be misled.
* [XML sums](https://github.com/nampara-ai/librarian/blob/fa700c12ce825497955c08cf8876f5b8c70e3345/crates/librarian-core/src/layout/invoice.rs#L628-L661) retain sign. Here basis plus VAT gives gross. Gross less prepaid plus rounding gives payable, using zero defaults for the latter adjustments. Both residuals are zero for both invoices. Empty lines and an absent XML line sum leave the two line-based checks inapplicable. No changed documents were used.

## Reproduction

Run in Bash from a scratch directory with repository access, Rust 1.96.0, Python 3.12, PyMuPDF 1.26.6 and lxml 6.1.1. Keep the temporary directory private. Each PDF has a unique key. The manifest holds the SHA-256 of the full download and its path under the Martigues response or an absolute URL. The XML pins cover the complete decoded streams. A successful PDF invocation requires exit zero and readable layout JSON. Count every failed or skipped input separately. The code prints selected observations and leaves all originals and full outputs in scratch.
The measured build used Cargo 1.96.0, locked dependencies from a local vendor cache checked against Cargo.lock, debug information off, and Linux x86-64. CLI SHA-256 `6c708f68b4abfb5fa73cdaf686ce981cf79e4cdd56bc2ee3a7411e3be47d7bd4`. The replay uses the same lockfile via Cargo. Install Tesseract 5.5.0 with eng and osd available and leave bundled OCR models unconfigured for the automatic runs. Local engines and paths can affect replay.
<details>
<summary>Download, verify, run and inspect the original inputs</summary>

```bash
set -eu
umask 077
export W="$(mktemp -d)"
git init -q "$W/src"
git -C "$W/src" fetch -q --depth=1 --no-tags https://github.com/nampara-ai/librarian.git fa700c12ce825497955c08cf8876f5b8c70e3345
git -C "$W/src" switch -q --detach FETCH_HEAD
test "$(git -C "$W/src" rev-parse HEAD)" = fa700c12ce825497955c08cf8876f5b8c70e3345
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR="$W/target"
(cd "$W/src" && cargo build --locked -p librarian-cli --bin librarian)
export BIN="$W/target/debug/librarian"
curl -fsSL 'https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8066/pdfium-linux-x64.tgz' -o "$W/engine.tgz"
echo "0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2  $W/engine.tgz" | sha256sum -c -
mkdir "$W/pdfium"
tar xzf "$W/engine.tgz" -C "$W/pdfium"
export LIB="$W/pdfium/lib/libpdfium.so"
echo "7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9  $LIB" | sha256sum -c -
cat > "$W/manifest" <<'INPUTS'
C3 83e174613bb0c9cadba53f5cc06e189d1d141d9afe0af5e1f2f8b1c15069c35b https://madada.fr/request/facture_dorganisation_du_feu_dar/response/16964/attach/3/MilleEtoiles%206921.pdf
M11 2289750c2a9ffadc9d388a17fcb71288cf4cda528693292400559dd146df98aa 11/2025%20juillet%20FACTURE.pdf
M14 52d4e1819834aba5d33c189d4be7a4a3a194c7b573cf6246bd853567be35d38f 14/2026%20juillet%20FACTURE.pdf
M3 247cea9faa5a1e612a0b1895a45d191cf4f78e565a96c3b369e2111b00ab1aa9 3/2024%20BON%20DE%20COMMANDE%20DEVIS%20FACTURE.pdf
M4 0aa7cfa0677be8d3f868e74d56ad92fba10a09b595e467d8bf195e307c7786d3 4/2024%20d%20cembre%20FACTURE.pdf
M5 fe0b0ec6b047430469e687a9bca0945b82e5e061ce25e62e27050a04297b7824 5/2024%20juillet%20FACTURE.pdf
M8 79214c26962533578d3a090213ebee5543598f778b1f99d4b643659c6bbc46aa 8/2025%20BON%20DE%20COMMANDE%20DEVIS%20FACTURE.pdf
M9 b91e6a54a53dfcbfcfc37b4d7a820b0e18108dae70dfe293e641c16a3b4302ae 9/2025%20d%20cembre%20FACTURE.pdf
INPUTS
python - <<'PY'
import os,hashlib,subprocess,json
from pathlib import Path
import fitz
from lxml import etree as E
from decimal import Decimal as D
from datetime import datetime
from collections import Counter
sha=lambda b:hashlib.sha256(b).hexdigest()
work=Path(os.environ['W']).resolve()
pdfium=Path(os.environ['LIB']).resolve()
binary=Path(os.environ['BIN']).resolve()
prefix='https://madada.fr/request/services_meteorologiques_pour_la_3/response/17836/attach/'
xml={'M5':'ec2c11a6705043dab7e02da8b60b2399a084d3563862b42e468ab4d4ccf4f7c5',
     'M11':'30dd76b55e41997e5d32de12009e60257dab385007022fc2ccc8aed625d101ed'}
config='98a95562cec2d4d289e58fe7ab45c046f643082243c11fbc9ed776099e367c46'
def examine(src,b):
    root=E.fromstring(b,E.XMLParser(no_network=True,load_dtd=False,resolve_entities=False))
    ns=root.nsmap
    head=root.find('rsm:ExchangedDocument',ns)
    sett=root.find('rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeSettlement',ns)
    dat=lambda e:datetime.strptime(e,'%Y%m%d').date().isoformat()
    issue=dat(head.findtext('ram:IssueDateTime/udt:DateTimeString',namespaces=ns))
    due=dat(sett.findtext('ram:SpecifiedTradePaymentTerms/ram:DueDateDateTime/udt:DateTimeString',namespaces=ns))
    curr=sett.findtext('ram:InvoiceCurrencyCode',namespaces=ns)
    amounts=[(E.QName(a).localname,a.text,a.get('currencyID')) for a in
             sett.findall('ram:SpecifiedTradeSettlementHeaderMonetarySummation/*',ns)]
    print(src.stem,'CII',issue,due,curr,amounts)
    page=fitz.open(src)[0]
    clip=lambda t:page.get_textbox(fitz.Rect(*t)).strip()
    print('key agrees',clip((358,113,435,128))==head.findtext('ram:ID',namespaces=ns))
    print('printed issue, service',*[clip(t) for t in [(345,129,435,144),(289,260,376,273),(289,273,375,287)]])
    cells=[clip(t) for t in [(331,321,376,335),(487,321,549,335),(492,522,549,536),(502,550,549,565),(492,642,549,656)]]
    print('price, line, net, VAT, TTC',cells)
    vals=[D(z.removesuffix('€').replace(' ','').replace(',','.')) for z in cells]
    byrole={k:D(v) for k,v,u in amounts if u in (None,curr)}
    roles=['TaxBasisTotalAmount','TaxTotalAmount','GrandTotalAmount']
    print('signed basis proxy, VAT and gross equality',[(curr=='EUR' and cells[i].endswith('€') and vals[i]==byrole[role]) for i,role in enumerate(roles,2)])

def measure(src,mode):
    out=work/(src.stem+'-'+mode)
    out.mkdir()
    cmd=[binary,'--json','parse',src,'-o',out,'--words']
    if mode!='xml':cmd+=['--ocr=auto' if mode=='auto' else '--ocr=off','--pdfium',pdfium]
    if mode=='save':cmd+=['--attachments']
    result=subprocess.run(cmd,capture_output=True,timeout=180)
    (out/'stderr').write_bytes(result.stderr)
    (out/'stdout').write_bytes(result.stdout)
    if result.returncode:raise RuntimeError(result.returncode)
    status=[json.loads(q)['status'] for q in result.stdout.splitlines() if q.strip()]
    data=json.loads((out/(src.stem+'.layout.json')).read_bytes())['document']
    inv=data.get('invoice') or {}
    print(src.stem,mode,status,'pages',len(data.get('pages',[])),'tiers',[r['tier'] for r in data.get('routing',[])],
          'invoice',bool(inv),'diffs',len(inv.get('differences',[])))
    if inv:
        print(' ',inv.get('currency'),len(inv.get('lines',[])),len(inv.get('taxes',[])))
        for name in ['issued','due']:
            print(' ',name,inv.get(name))
        for k,v in inv.get('totals',{}).items():
            print(' ',k,v)
        if mode=='pdf':
            page=fitz.open(src)[0]
            for k,v in dict(inv['totals'],issued=inv['issued'],due=inv['due']).items():
                if not v.get('bbox'):continue
                q=v['bbox']; x,y=q['x'],q['y']
                rect=fitz.Rect(x,y,x+q['w'],y+q['h'])
                print(k,'inside', [g[4] for g in page.get_text('words') if fitz.Point((g[0]+g[2])/2,(g[1]+g[3])/2) in rect])
    if mode=='save':
        print(' saved hashes',[sha(q.read_bytes()) for q in out.rglob('*') if q.is_file() and q.suffix.lower()=='.xml'])
    return bool(inv)
t=Counter()
for line in (work/'manifest').read_text().splitlines():
    key,h,u=line.split()
    src=work/(key+'.pdf')
    try:
        if not src.exists():
            subprocess.run(['curl','-fsSL','--retry','2','--max-time','60',u if u.startswith('https://') else prefix+u,'-o',src],check=True)
        assert sha(src.read_bytes())==h
    except Exception as e:
        print(key,'unrun',type(e).__name__); t['unrun']+=1;continue
    modes=['pdf']
    if key in xml:
        modes.extend(['save','auto'])
        try:
            d=fitz.open(src)
            assert sha(d.xref_stream(75))==config
            b=d.xref_stream(76)
            assert sha(b)==xml[key] and d.embfile_get(0)==b
            examine(src,b)
            src.with_suffix('.xml').write_bytes(b)
            modes.append('xml')
        except Exception as e:
            print(key,'XML unavailable',type(e).__name__);t['xml_unrun']+=1
    for mode in modes:
        try:
            hit=measure(src.with_suffix('.xml') if mode=='xml' else src,mode)
            t[mode+('_invoice' if hit else '_no_invoice')]+=1
        except Exception as e:
            print(key,mode,'failed',type(e).__name__,getattr(e,'args',())[:1] if isinstance(e,RuntimeError) else '')
            t[mode+'_failed']+=1
print(dict(t))
PY
```

</details>
