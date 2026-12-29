# Independent Examination: Electronic Invoice Reader (`claude/sleepy-galileo-wvmojh`)

## 1. Scope and Provenance

| Item | Value |
| --- | --- |
| Examination date | 2026-12-28 |
| Repository | `https://github.com/nampara-ai/librarian` |
| Branch under examination | `claude/sleepy-galileo-wvmojh` |
| Exact revision under examination | `88d77a90afdce11dde00d88adce8de16fc4ac456` (electronic invoice commit `e1cc6a7903888673bd4f4b8fdc14b7bb1e4e5b99`) |
| Publication branch | `codex/independent-invoice-examination-20261228` (from `origin/main` `0d55e300d31a006606e8d001886112e7c3e20fc6`) |
| Source document URL | `https://madada.fr/request/services_meteorologiques_pour_la_3/response/17836/attach/11/2025%20juillet%20FACTURE.pdf` |
| Source PDF size / format | 158,264 bytes, PDF 1.7, 1 page (612 x 792 pt), tagged (`/Marked true`), Producer `mustangproject (via mustangproject.org 2.5.1)` |
| Source PDF SHA-256 | `2289750c2a9ffadc9d388a17fcb71288cf4cda528693292400559dd146df98aa` |
| Embedded stream `/AF[0]` (`21 0 R`, `factur-x.xml`) | 1,426 bytes, SHA-256 `98a95562cec2d4d289e58fe7ab45c046f643082243c11fbc9ed776099e367c46` (non-invoice Java Logback `<configuration>` XML) |
| Embedded stream `/AF[1]` & `/Names/EmbeddedFiles` (`23 0 R`, `factur-x.xml`) | 5,497 bytes, SHA-256 `30dd76b55e41997e5d32de12009e60257dab385007022fc2ccc8aed625d101ed` (Factur-X 1.0 MINIMUM CII `rsm:CrossIndustryInvoice`) |
| PDFium runtime | Chromium/8066 `pdfium-linux-x64.tgz`, SHA-256 `0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2` |
| Rust compiler | `rustc 1.100.0 (0ef1bc386 2026-11-09)` |

To keep identifying information and sensitive financial details outside Git, party names, postal addresses, contact details, legal/tax identifiers, document/order numbers, and vendor contract amounts are omitted from this report and replaced by symbolic placeholders (`N`, `T`, `G`). The companion script [`reproduce.py`](reproduce.py) downloads the public PDF into a temporary directory outside the repository, verifies all three SHA-256 digests above, and constructs every controlled variation dynamically from PDF structure and XML tags.

## 2. Executive Summary

Galileo's implementation at `88d77a90` accurately parses the embedded Factur-X 1.0 MINIMUM CII XML, tolerates two real-world schema omissions (missing `format="102"` on `udt:DateTimeString` and missing `currencyID` on `ram:TaxTotalAmount`), correctly joins French space-grouped monetary totals when grounding `document.invoice.totals`, avoids false positives on statutory late-payment penalty clauses, renders clean standalone XML Markdown without silent field loss, and reliably detects outright missing grand totals, internal XML arithmetic errors, and mismatched invoice numbers.

On this authentic municipal invoice, however, the examination established **six consequential findings** (four demonstrated defects in grounding, reconciliation, table reconstruction, and embedded-file discovery, plus two significant reconciliation blind spots):

1. **False visual provenance for `issued` date and silent omission of a real 3-day date discrepancy (Observed + Demonstrated).** The printed invoice issue date and the XML `IssueDateTime` disagree by 3 days. Because `Shown::date` searches the entire page without label context, `invoice.issued` is falsely grounded (`page: 1`, `y = 263.32`) to the contract service-period start date, which happens to fall 3 days after the printed issue date. Zero differences are reported.
2. **Summary table reconstruction corrupts the invoice's printed totals and conflicts with `document.invoice.totals` (Observed + Demonstrated).** In the Markdown and layout JSON, `split_columns` splits French space-grouped totals (`D DDD,00 €`) across two table columns (`D` | `DDD,00 €`) inside a single PDF `<TD>` cell; `settle_headers` forces the `Total net HT` row to `<th>`; and `deepen` assigns `rowspan="2"` to the VAT amount so it spans both the VAT row and the blank discount (`Remise`) row.
3. **Label-blind total reconciliation silently accepts swapped totals (Demonstrated).** Swapping the printed VAT and Grand Total cells on the page yields zero differences, with `totals.tax` grounded to the `Total TTC` row and `totals.gross`/`payable` grounded to the `TVA` row.
4. **Silent bypasses of `foreign()` when a total repeats elsewhere on the page (Demonstrated via A/B controls).** Because the single-line invoice prints the net total both in the line-item table and in `Total net HT`, tampering `Total net HT` causes `totals.net` to rebind silently to the line-item table, leaving detection entirely to `foreign()`. Controlled experiments demonstrate three bypasses of `foreign()`:
   - **`invoice.numbers` code-field pollution:** XML non-monetary codes (`TypeCode = 380`, `PaymentMeans/TypeCode = 30`, postcodes) are inserted into `known`. Changing `Total net HT` to `380,00 €` yields **0 differences**, whereas the identical edit to `381,00 €` yields **1 difference**.
   - **Two-decimal filter:** Changing `Total net HT` to an integer amount (`8 500 €`, matching the invoice's own unit-price format) yields **0 differences**.
   - **1.5 pt right-edge column tolerance (`BESIDE`):** Shifting `381,00 €` left by 3.0 pt yields **0 differences**.
5. **Unchecked real discrepancies between the visible invoice and embedded XML (Observed + Demonstrated).** Real discrepancies in issue date (+3 days), seller postal city/postcode, conflicting visual payment terms vs XML due date, empty XML VAT registration vs printed VAT ID, and omitted purchase-order / billing-period references produce zero findings. Replacing both seller and buyer names in XML with fabricated entities still produces zero findings. Under Factur-X MINIMUM (no XML line items), tampering with the line-item unit price produces zero findings.
6. **PDF `/Catalog /AF` blind spot (Observed + Demonstrated).** The source PDF's `/Catalog /AF` array contains two `/Filespec` entries both named `factur-x.xml`: `/AF[0]` (`21 0 R`, a stray 1,426-byte Java Logback configuration) and `/AF[1]` (`23 0 R`, the 5,497-byte Factur-X invoice), while `/Names/EmbeddedFiles` lists only `/AF[1]`. Because `enclosed()` relies exclusively on PDFium's `/Names/EmbeddedFiles` view, `/AF[0]` is invisible (neither extracted with `--attachments` nor counted as unread), and a PDF/A-3 invoice linked only via `/Catalog /AF` yields `invoice: null`.

## 3. Independent Reconciliation of Source Document and Embedded Data

Before inspecting or executing Galileo's code, the rendered page (250 DPI PNG via `pdftoppm` and raw PDF text/content streams) was read independently and frozen, then reconciled against the PDF catalog and embedded XML streams.

### 3.1 PDF Container Structure

- **PDF/A-3 metadata (XMP):** Declares `fx:DocumentFileName = factur-x.xml`, `fx:DocumentType = INVOICE`, `fx:Version = 1.0`, `fx:ConformanceLevel = MINIMUM`, `xmp:CreateDate = 2025-07-07T09:10:59+02:00`.
- **Duplicate `/AF` entries:** `/Catalog /AF` references `[3 0 R, 4 0 R]`, both carrying `/F (factur-x.xml)` and `/UF (factur-x.xml)`.
  - `3 0 R` (`/AFRelationship /`, `/Subtype /`) resolves to stream `21 0 R` (1,426 bytes), a Logback XML configuration (`<configuration>` with `<logger name="fr.finances.gouv.fr" ...>`), consistent with a Chorus Pro / Mustangproject packaging artifact.
  - `4 0 R` (`/AFRelationship /Data`, `/Subtype /text#2fxml`) resolves to stream `23 0 R` (5,497 bytes), the Factur-X 1.0 MINIMUM CII XML.
- **`/Names /EmbeddedFiles` (`14 0 R`):** Lists only `(factur-x.xml) 4 0 R`.
- **Bottom banking-details box:** A bordered white rectangle below `Détails bancaires` (`66.864, 59.784, 483.31, 69.24` in PDF user space). Direct inspection of content stream `25 0 R` confirms it contains only a single space character `( )`; no hidden bank-account text lies beneath the box.

### 3.2 Visual Page vs. Embedded Factur-X XML (`23 0 R`)

Let `N` denote the single-line net contract price (`D DDD,00 €`), `T = 0.20 * N` the 20% VAT (`DDD,00 €`), and `G = N + T = 1.20 * N` the gross TTC total (`D DDD,00 €`).

| Dimension | Rendered PDF (Frozen Visual Reading) | Embedded `factur-x.xml` (`23 0 R`) | Independent Verdict |
| --- | --- | --- | --- |
| Document kind | `FACTURE` | `TypeCode = 380` (commercial invoice) | Match |
| Invoice number | `<INVOICE_NUMBER>` beside `Facture N°` | `ExchangedDocument/ID = <INVOICE_NUMBER>` | Match |
| Issue date | `D_issue` (DD/MM/YYYY beside `Le`) | `IssueDateTime = D_issue + 3 days` (matches PDF creation date and contract start date; lacks `format="102"`) | **Real discrepancy (+3 days)** |
| Contract / billing period | `Du (D_issue + 3 days) au (+1 year)` | `BillingSpecifiedPeriod/Description` empty | Present visually only |
| Due date / payment terms | Internally conflicting text: 30 days end-of-month AND payable upon receipt; no printed due date | `DueDateDateTime = IssueDateTime + 30 days` (lacks `format="102"`) | **Ambiguity / discrepancy** |
| Purchase order reference | Present in row 2 of line-item table | `BuyerOrderReferencedDocument` empty | Present visually only |
| Seller name | `<FIRST> <LAST>` (brand logo in top-left raster image) | `MONSIEUR <FIRST> <LAST>` (uppercase + honorific) | Equivalent entity, different formatting |
| Seller legal ID | 9-digit SIREN labeled `Siret` | 14-digit SIRET (`schemeName="1"`, same 9-digit prefix) | Consistent (XML more complete) |
| Seller VAT ID | Valid French `FR...` VAT number printed | `SpecifiedTaxRegistration/ID` empty | Present visually only |
| Seller postal address | Street + alpine-department postcode/city | Empty street + different Mediterranean-department postcode/city (`FR`) | **Real discrepancy (different department/city)** |
| Buyer name | `Ville de <MUNICIPALITY>` + department line | `<MUNICIPALITY>` (uppercase) | Abbreviated match |
| Buyer legal ID | Not printed | 14-digit municipal SIRET (`schemeName="1"`) | XML-only |
| Buyer postal address | Street + CEDEX postcode + `<MUNICIPALITY> Cedex` | Empty street + geographic postcode in same municipality (`FR`) | Minor CEDEX vs geographic postcode difference |
| Currency | `€` (EUR) | `InvoiceCurrencyCode = EUR` | Match |
| Line items | 1 billed line: Qty `1`, Unit HT `N` (no decimals, `D DDD €`), VAT `20%`, Total HT `N` (`D DDD,00 €`) | None (`urn:factur-x.eu:1p0:minimum` has no lines or tax breakdown) | Profile limitation |
| Header monetary totals | `Total net HT = N`, `TVA 20% = T`, `Remise = blank`, `Total TTC = G` | `TaxBasisTotalAmount = N`, `TaxTotalAmount = T` (lacks `currencyID`), `GrandTotalAmount = G`, `DuePayableAmount = G` | **Exact arithmetic and cross-layer match** (`N + T = G`, `0.20 * N = T`) |
| Payment means / bank | `Détails bancaires` box empty | `TypeCode = 30`, creditor account/institution empty | Match (both absent) |
| Non-total numbers on page | Late-payment penalty `15%`, statutory fixed recovery fee `40€`, `30` days, PO number | Not part of monetary summation | Non-invoice clauses (must not trigger false positives) |

## 4. Measured Execution on Unmodified Invoice

Commands run against the detached worktree at `88d77a90afdce11dde00d88adce8de16fc4ac456`:

```bash
librarian --json parse invoice.pdf -o out_default --words --ocr=off --pdfium libpdfium.so
librarian --json parse invoice.pdf -o out_auto --words --pdfium libpdfium.so
librarian --json parse invoice.pdf -o out_attachments --words --attachments --ocr=off --pdfium libpdfium.so
librarian --json parse factur-x.xml -o out_xml --words
```

### 4.1 Observed Field Grounding (`document.invoice` in `invoice.layout.json`)

| Field | Extracted Value | Reported Page / `bbox` (`x, y, w, h`) | Actual Words at Reported `bbox` | Evaluation Against Source Evidence |
| --- | --- | --- | --- | --- |
| `file` / `syntax` / `profile` / `kind` / `currency` | `factur-x.xml`, `cii`, `urn:factur-x.eu:1p0:minimum`, `380`, `EUR` | n/a | n/a | Correct |
| `number` | `<INVOICE_NUMBER>` | `p1 (361.03, 117.31, 71.75, 7.53)` | `<INVOICE_NUMBER>` beside `Facture N°` | **Correct** |
| `issued` | `D_issue + 3 days` | `p1 (307.78, 263.32, 66.59, 7.71)` | Contract-period start date inside `Date / Du ... au ...` | **False provenance**: points to service-period start, not printed issue date `Le <D_issue>` at `y = 133.21` |
| `due` | `IssueDateTime + 30 days` | ungrounded (`None`) | none | Accurate ungrounded state; discrepancy with payment terms not flagged |
| `seller.name` | `MONSIEUR <FIRST> <LAST>` | ungrounded (`None`) | none | Missed visible `<FIRST> <LAST>` at `y = 114.97` due to exact-token-sequence match including honorific |
| `buyer.name` | `<MUNICIPALITY>` | `p1 (500.14, 163.01, 47.67, 9.34)` | `<MUNICIPALITY>` inside `Ville de <MUNICIPALITY>` | Partial-token match; correct entity line |
| `totals.net` | `N` | `p1 (494.29, 525.25, 43.17, 9.29)` | `D DDD,00` beside `Total net HT` | **Correct** (space-grouped thousands joined) |
| `totals.tax` | `T` | `p1 (503.60, 553.81, 33.86, 9.29)` | `DDD,00` beside `TVA 20%` | **Correct** |
| `totals.gross` | `G` | `p1 (494.29, 645.14, 43.17, 9.31)` | `D DDD,00` beside `Total TTC :` | **Correct** |
| `totals.payable` | `G` | `p1 (494.29, 645.14, 43.17, 9.31)` | `D DDD,00` beside `Total TTC :` | **Correct** |
| `differences` | omitted (empty) | n/a | n/a | Misses real issue-date and address discrepancies (see Section 5) |

### 4.2 Observed Routing, Attachments, Tables, and Standalone XML

- **Routing (`--ocr=off`):** Page 1 is routed `tier: "ocr"` with a single reason `"image region has not been read by local OCR"` for the top-left header brand logo (`62.52, 55.89, 189.41, 54.72`). Under default `--ocr=auto` with no local OCR engine installed, CLI status is `"degraded"` with `unread_pages: [1]`, while `document` JSON is byte-identical.
- **Attachments (`--attachments`):** Extracts exactly 1 file (`factur-x.xml`, 5,497 bytes, SHA-256 `30dd76b5...`) and parses it cleanly. The stray `/AF[0]` Logback XML (`21 0 R`) is not extracted and not reported as unread.
- **Line-item table (Table 1, `elements[11]`):** Reconstructed cleanly as 3 rows x 5 columns (`evidence: "declared"`), preserving `D DDD €` and `D DDD,00 €` intact and stripping the PDF's U+200B zero-width space from `Prix Unitaire HT`.
- **Summary table (Table 2, `elements[12]` and `invoice.md`):** Reconstructed as **4 rows x 4 columns** (`evidence: "declared"`), corrupting the totals in both Markdown and layout JSON:
  - Row 0 (`header: true`): `Conditions de paiement` | `Total net HT` | `D` | `DDD,00 €`
  - Row 1–2: `TVA 20%` and `Remise` share a **`rowspan="2"`** amount cell `DDD,00 €` (leaving `Remise` visually associated with the VAT amount instead of blank)
  - Row 3: `Détails bancaires` | `Total TTC :` | `D` | `DDD,00 €`
- **Table sum accounting (`summary.amounts`):** `{"in_tables": 0, "proved": 0}`. Verified in `crates/librarian-core/src/layout/sums.rs:21` (`const FEW: usize = 6;`): a table with fewer than 6 amounts is intentionally skipped by table-sum proof.
- **Standalone XML (`librarian parse factur-x.xml`):** Produces deterministic Markdown with tables for header details, seller, buyer, totals, and an `## Other values` list containing all 6 unmapped non-empty XML leaves (business process `A1`, seller/buyer SIRETs with `schemeName 1`, trading business name, contact person, payment means `30`). No data are silently dropped.

## 5. Consequential Defects, Source Mechanisms, and Controlled Experiments

All controlled experiments modify copies of the authentic PDF via `qpdf --qdf` + `fix-qdf` and execute the unmodified `librarian` binary built at `88d77a90`. Every result below is reproducible via `reproduce.py`.

### 5.1 False Provenance for `issued` Date and Unreported Date Discrepancies

- **Observed:** On the unmodified invoice, `invoice.issued` (`D_issue + 3 days`) receives `page: 1`, `bbox (307.78, 263.32, 66.59, 7.71)`, which covers the service-period start date rather than the printed invoice date (`y = 133.21`). `differences` is empty.
- **Mechanism:** `Invoice::place` (`crates/librarian-core/src/layout/invoice.rs:439-442`) calls `shown.date(value)` (`invoice.rs:337-360`), which searches the flattened page token stream for any formatting of the date without checking surrounding labels (`Le`, `Date de facture`, `Du ... au ...`), and never calls `lacks(...)` on `issued` or `due`. (Not reporting missing dates is documented in `docs/PARSING_FOUNDATION.md:518`, but emitting a `bbox` on an unrelated date creates misleading provenance.)
- **Controlled Experiments:**
  - **1A (`1a_period_day_shifted`):** Changing only the contract-period start day by +1 day (leaving the printed issue date and XML untouched) causes `issued.page` and `issued.bbox` to become `None`, proving the baseline provenance was an accidental collision with the service period. `differences` remains empty.
  - **1B (`1b_xml_issue_date_2099`):** Changing XML `IssueDateTime` to `20991231` yields `issued.page = None` and **0 differences**.

### 5.2 Summary Table Corruption: Column Split, Forced Header Row, and Spurious `rowspan="2"`

- **Observed:** Despite the PDF tag tree encoding each summary total (`MCID 28` for `Total net HT`, `MCID 33` for `Total TTC`) as a single `<TD>` cell, `invoice.md` and `elements[12]` split both 4-digit French totals across columns 2 and 3 (`D` | `DDD,00 €`), mark `Total net HT` as `<th>`, and give the VAT amount `rowspan="2"` across `TVA 20%` and `Remise`. Thus `invoice.md` contradicts `document.invoice.totals` within the same parse run.
- **Mechanisms:**
  1. **Thousands-separator split:** In `crates/librarian-core/src/layout/tables/shaped.rs:230`, `from_shape` invokes `split_columns(ctx, &mut table)` unconditionally even for declared (`spelled == true`) tagged tables (unlike `split_rows`, `part_heading`, and `isolate_schedule`, which are gated by `if !spelled`). Inside `tables/refine.rs:74-82`, `pieces()` explicitly refuses to join adjacent numeric words (`!(value(&before.text) && value(&word.text))`), so PDFium's `"D"` and `"DDD,00"` are always separate `Piece`s. In this invoice's 9.96 pt Verdana font, the space-thousands gap is 5.18–5.49 pt (`>= 0.5 * 9.96 = 4.98 pt`), passing the gap threshold in `corridor()` (`refine.rs:426`). Because 2 of 3 body rows have a leading numeric piece (`left = 2 >= 3/2`) and all 3 have a trailing numeric piece (`right = 3 >= 3/2`), `corridor()` returns the midpoint `x = 500.7935` (exact match to column 3's emitted `x = 500.79345703125`), slicing the cell.
  2. **Forced header row:** Because the tagged table has no `<TH>` elements, `shaped.rs:245-247` calls `settle_headers()`, where `heading.max(1)` (`refine.rs:887`) unconditionally marks row 0 (`Total net HT`) as header cells.
  3. **Spurious `rowspan="2"` on VAT:** In `crates/librarian-core/src/layout/tags.rs:730-763`, `deepen()` computes row 1's vertical band from all other columns in row 1 (`band(1, col2)`), which includes the tall multi-line payment-terms cell (`y = 545.48..630.84`, `cy = 588.16`). Because row 2 (`Remise`, `y = 599.65..607.06`) ends above `630.84`, `(first.y + last.bottom()) / 2 = 576.27` is closer to the VAT cell `T` (`cy = 558.46`) than `first.cy()` (`588.16`), so `deepen()` erroneously expands the VAT cell to `rowspan = 2` across `Remise`.
- **Controlled Experiment 5A (`5a_tighten_thousands_gap`):** Tightening only the TJ kerning before the space glyph `<0003>` in Table 2's two 4-digit totals by `150` thousandths of an em (~1.5 pt, preserving the exact words and space glyph) reduces the gap below `0.5 * size`. Table 2 immediately reconstructs as **3 columns** with intact `D DDD,00 €` values. Row 0 remains `header: true` and row 1's amount remains `rowspan: 2`, confirming all three mechanisms are independent.

### 5.3 Label-Blind and Position-Blind Total Grounding

- **Mechanism:** `Invoice::place` (`crates/librarian-core/src/layout/invoice.rs:504-524`) grounds every total via `shown.sizes(v).pop()`—taking the last matching number anywhere on the document without binding to row captions, table structure, or ordering.
- **Controlled Experiment 3A (`3a_swap_tax_and_gross`):** Swapping the printed VAT cell (`y = 553.81`) and `Total TTC` cell (`y = 645.14`) on the PDF produces **0 differences**. The JSON output grounds `totals.tax` to the `Total TTC` row (`y = 645.16`) and `totals.gross`/`payable` to the `TVA 20%` row (`y = 553.79`).

### 5.4 Silent Bypasses of `foreign()` on Tampered Totals

When a total also appears elsewhere on the page (here `N` appears in the line-item table and in `Total net HT`), altering `Total net HT` causes `totals.net` to fall back silently to the line-item table (`y = 324.47`), so `lacks()` does not trigger and detection depends solely on `Invoice::foreign` (`crates/librarian-core/src/layout/invoice.rs:538-625`).

- **Mechanism A (`invoice.numbers` code-field pollution):** `parse/invoice.rs:130-134` appends *every* numeric XML leaf element—including `ExchangedDocument/TypeCode` (`380`), `PaymentMeans/TypeCode` (`30`), and postal codes—into `invoice.numbers`. `Invoice::foreign` (`layout/invoice.rs:552, 574-575`) places all of `invoice.numbers` into `known` and skips any page amount matching a value in `known`.
  - **Controlled Experiment 4A (`4a_tamper_net_to_380_typecode`):** Tampering `Total net HT` to `380,00 €` (right-aligned in the exact total column) produces **0 differences**; `totals.net` quietly rebinds to `y = 324.47`.
  - **Controlled Experiment 4B (`4b_tamper_net_to_381_control`):** Changing only that single digit to `381,00 €` (absent from XML) immediately triggers **1 difference**: `page 1 shows 381,00 among the amounts, which the data do not have`.
- **Mechanism B (two-decimal requirement):** `layout/invoice.rs:581-583` ignores any printed number without exactly two decimal digits after `.` or `,`.
  - **Controlled Experiment 4C (`4c_tamper_net_no_decimals`):** Tampering `Total net HT` to `8 500 €` (no decimals, matching the invoice's own `Prix Unitaire HT` format) produces **0 differences**.
- **Mechanism C (1.5 pt alignment tolerance):** `layout/invoice.rs:539, 593` requires `(other.right() - bbox.right()).abs() <= 1.5` against at least two placed amounts.
  - **Controlled Experiment 4D (`4d_tamper_net_381_shifted_3pt`):** Shifting the tampered `381,00 €` from Experiment 4B left by 3.0 pt produces **0 differences**.
- **Factur-X MINIMUM line-item blind spot (Experiment 4E, `4e_tamper_unit_price_minimum`):** Because Factur-X MINIMUM carries no XML line items (`lines: []`), tampering `Prix Unitaire HT` in Table 1 (`y = 324.60`) produces **0 differences**.

### 5.5 Unchecked Party and Metadata Discrepancies

- **Observed & Mechanism:** `Party.address` is `Vec<String>` and is never searched on the page (`layout/invoice.rs:39, 433-438`). `party.name` and `party.vat` are searched via `Shown::text` (exact normalized alphanumeric token sequence), so adding a legal title (`MONSIEUR`) in XML prevents grounding against `<FIRST> <LAST>`, while `lacks()` is never called on parties. Legal IDs (`SpecifiedLegalOrganization/ID`) are ignored by `parse/invoice.rs:176-196` and `SpecifiedTaxRegistration/ID` requires `schemeID="VA"`.
- **Controlled Experiment 2A (`2a_unrelated_parties`):** Replacing both `SellerTradeParty/Name` and `BuyerTradeParty/Name` in XML with completely unrelated organizations produces `seller.name.page = None`, `buyer.name.page = None`, and **0 differences**.

### 5.6 PDF `/Catalog /AF` Embedded-File Discovery

- **Observed & Mechanism:** `enclosed()` (`crates/librarian-native/src/parse.rs:1016-1039`) iterates only `pdf.attachments().iter()`, which in PDFium reads `/Names/EmbeddedFiles` and does not traverse `/Catalog /AF`.
- **Controlled Experiments:**
  - **6A (`6a_af_only_no_embeddedfiles`):** Removing `/Names 7 0 R` so `factur-x.xml` remains linked solely through `/Catalog /AF` causes `librarian` to emit `invoice: null` with zero unread-attachment warnings.
  - **6B (`6b_both_xmls_in_embeddedfiles`):** Placing both `3 0 R` (Logback XML) and `4 0 R` (Factur-X XML) into `/Names/EmbeddedFiles` demonstrates positive resilience when both are listed there: `enclosed()` rejects the Logback XML, parses the Factur-X XML, and adds `"the file holds 1 other file(s), which are not read"` to `routing.reasons`.

## 6. Verified Strengths and Positive Controls

To verify that reconciliation works as intended within its core scope, three positive controls were run on the same authentic invoice:

| Control | Modification | Measured Outcome |
| --- | --- | --- |
| **7A (`7a_control_tamper_gross`)** | Alter visible `Total TTC` so `G` no longer appears anywhere on the page | **Detected (3 differences):** missing `gross`, missing `payable`, and foreign tampered amount in column |
| **7B (`7b_control_xml_sum_mismatch`)** | Set XML `GrandTotalAmount` and `DuePayableAmount` to `1900` (while `N + T != 1900`) | **Detected (4 differences):** missing `gross`, missing `payable`, foreign printed `G`, and XML sum violation (`the total in the data come to ..., not to 1900`) |
| **7C (`7c_control_xml_bad_number`)** | Alter XML `ExchangedDocument/ID` to `INVALID-INV-999` | **Detected (1 difference):** `no page shows the number INVALID-INV-999` |

Additional verified strengths on the unmodified invoice:
- Tolerant CII parsing handles missing `format="102"` on dates and missing `currencyID` on `TaxTotalAmount`.
- `Shown::of` (`layout/invoice.rs:242-275`) reliably reconstructs French space-grouped numbers (`D` + `DDD,00`) from separate PDFium word tokens for `invoice.totals` grounding.
- Non-invoice monetary figures (`15%`, `40€`, `30`, PO number) produce zero false positives.
- Standalone XML conversion preserves every unmapped non-empty leaf under `## Other values`.

## 7. Reproduction Instructions

1. Build `librarian` at commit `88d77a90afdce11dde00d88adce8de16fc4ac456` in an isolated worktree (leaving `main` and Galileo's branch untouched):
   ```bash
   git fetch origin claude/sleepy-galileo-wvmojh
   git worktree add --detach /tmp/galileo-wt 88d77a90afdce11dde00d88adce8de16fc4ac456
   cargo build --manifest-path /tmp/galileo-wt/Cargo.toml --bin librarian --target-dir /tmp/galileo-target
   ```
2. Obtain PDFium Chromium/8066 (`libpdfium.so` for Linux x86_64, archive SHA-256 `0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2`) and ensure `qpdf` (`qpdf`, `fix-qdf`) is installed.
3. Run the independent verification script:
   ```bash
   python3 review/independent-invoice-examination/reproduce.py \
     --librarian /tmp/galileo-target/debug/librarian \
     --pdfium /path/to/libpdfium.so
   ```
   Pass `--json` for machine-readable redacted output (19 automated verification assertions covering baseline, controlled experiments `1A`–`6B`, and positive controls `7A`–`7C`).
