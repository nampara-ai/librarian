# Five-family cash flow study

The [manifest](inputs.json) fixes the publisher files, column bands, line joins, reading order, account probes and two private answer fingerprints. Source preparation used publisher prints before any prediction on these pages. We chose six statements from five annual reports for specific physical and accounting features. All seven reference pages passed verification and remained in the sample.

| Key | Reporting scope | Archive entry | PDF page | Rows | Amounts | Negative | Dashes |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| c0 | Alliant Energy Corporation | B 37 | 31 | 30 | 87 | 38 | 3 |
| c1 | WEC Energy Group, Inc. | A 80 | 50 | 43 | 112 | 55 | 17 |
| c2 | Old National Bancorp | A 19 | 78 | 47 | 134 | 55 | 7 |
| c3 | Old National Bancorp (parent company only) | A 19 | 135 | 22 | 57 | 26 | 9 |
| c4 | Empire State Realty Trust, Inc. | B 38 | 73 and 74 | 58 | 139 | 57 | 35 |
| c5 | MP Materials Corp. and Subsidiaries | A 52 | 72 | 48 | 119 | 46 | 25 |
| Total | Five families | | 7 pages | 248 | 648 | 277 | 96 |

Each statement includes three descending years. In [archive A](../instance_dots9/acquisition.json) they span 2025 through 2023. In [archive B](../instance_dotrep9/acquisition.json) they span 2024 through 2022. Alliant prints millions below the years. WEC prints decimal millions next to the years. The other five pages use thousands on the same line as the years with different caption wording. Empire State prints its header twice and repeats two cash totals with different labels. WEC and Old National have wrapped account names. MP Materials prints a three-part reconciliation. Alliant and WEC have repeated labels. Both Old National statements print the same three net income figures. Their three closing balances differ in every year. Each page carries an account absent from its counterpart, tested in both directions. The Old National queries use separate page indices.

## Reference and limits

The public originals came from earlier acquisition archives. Each of the five reports had an empty candidate list on the earlier dot-leader screen. Alliant and Old National had previously been inspected during [selection](../instance_receiptguard/PROTOCOL.md). The present search used printed headings and layouts. It included cash flow pages from LCI, Clarivate and Merchants Bancorp. The [overlap screen](overlap.json) found zero original hash, URL or publisher ID matches across 26 earlier input manifests. It also found zero identical files, normalized page tokens or grayscale thumbnail signatures against 278 earlier financial inputs, 200 DP files and 1,010 ParseBench files. This is a targeted sample from previously screened reports. Shared templates, source familiarity, related entities and dependent rows limit statistical interpretation.

The [preparer](prepare.py) reuses [the earlier geometric transcription](../instance_receipts10/prepare.py). It checks original and extracted page renderings, native labels and amounts, and Poppler text and word positions. The two PDF readers share the source text layer. The [independent checks](verification.json) cover 54 section subtotals, 18 net changes, 18 closing balances, 12 interyear carries, nine component sums and both issuer-specific labels. All 96 empty positions contain printed dash marks. They remain separate from numeric amounts. Marked regions cover the complete primary statements through closing cash and the included reconciliations and supplemental lines at Empire State and MP Materials.

The four additional Alliant supplemental rows below closing cash use a currency symbol inside the parentheses for four negative figures. This spelling lies outside the common reference grammar. An [independent diagnostic](appendix.py) checks those 12 positions against separate [precommitted keys](appendix.json). Both readers must agree on the entire line and the isolated amount token in each band before the test. Lookup requires a matching physical label and a unique period and column. A credited amount requires unheld current evidence, the complete printed spelling including currency and sign, and exact decimal equality. Scoped matches also require printed issuer and units. Record the 12-position result separately. Unkeyed output on this box can appear in the primary scorer's extra-label count. Preserve every such claim for inspection.

Use the [ordinary primary scorer](../forensic_receipts/grade.py) and the [addressed lookup probe](lookup.py). Keep the original incoming, first checked, later development and deliberate deletion results separate. Expect 648 amount positions in each ordinary arm. The two paired labels supply two additional present and two absent queries. A refusal on the counterpart test records withholding. The tests make no inference about the economic value of an absent label.

## Reproduction

From the repository root, supply a private WORK directory outside the repository. Leave pdfs absent on startup. The preparer can use cached originals at WORK/raw/c0.pdf through WORK/raw/c5.pdf or fetch the pinned public originals. Both Old National inputs use the same original bytes. Use Python 3.12, PyMuPDF 1.26.6, blake3, curl and Poppler. For extraction supply a new NATIVE directory, a new INDICES directory and the three previously pinned executable or library paths. Save the candidate version before extracting.

```sh
set -eu
umask 077
P=tools/bench/instance_filing11
sha256sum -c "$P/SOURCE.sha256"
python -B "$P/prepare.py" "$WORK"
python -B "$P/verify.py" "$WORK" | cmp - "$P/verification.json"
python -B "$P/appendix.py" "$WORK" | cmp - "$P/appendix.json"
bash tools/bench/forensic_witness/frozen.sh "$WORK" "$NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
python -B tools/bench/forensic_receipts/grade.py filing11 "$WORK" "$NATIVE" --export "$INDICES"
python -B "$P/lookup.py" --root "$WORK" --layouts "$NATIVE/layouts" --indices "$INDICES"
python -B "$P/appendix.py" "$WORK" --layouts "$NATIVE/layouts" --indices "$INDICES"
```

To regenerate the overlap inventory, repeat the command in [the three-family protocol](../instance_receipts10/PROTOCOL.md) with this study’s WORK and F set to P. Supply its earlier PDF directories in the same order and append the five later PDF directories for receipts10, receiptconfirm, receiptlast, receiptscale and receiptguard. The stored comparison used cached earlier signatures and fresh signatures for the subsequent inputs.
