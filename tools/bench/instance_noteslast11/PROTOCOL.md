# Final paired bank notes

This study registers the two further eligible issuer pairs identified in the same archival print screen as [the initial study](../instance_notes11/PROTOCOL.md) and [the first replication](../instance_notesrep11/PROTOCOL.md). Each issuer supplies a parent-only cash statement and the corresponding consolidated cash statement. Each statement occupies the second page of a two-page slice. Assess scope attribution before checking the matched amounts. Keep every unavailable and withheld answer in the accounting.

[Selection](selection.json) fixes the two original reports and four page pairs after printed eligibility screening and before building the amount keys. Its SHA256 is 0b3aba46f82384f333b09f1ac10c799abad0fc7d644abab318509c1654628434. Source preparation used publisher print exclusively. The preparer ran no reader predictions. The [source verifier](verify.py) requires every enrolled report and page pair to agree with [archive A](../instance_dots9/acquisition.json) or [archive B](../instance_dotrep9/acquisition.json).

| Report | Archive | Parent pages | Consolidated pages | Evidence and reason |
| --- | --- | --- | --- | --- |
| California BanCorp | A 18 | 172,173 | 103,104 | Local positive control. The second page repeats the parent label below a consolidated notes header. The first page repeats the qualifier above both the balance sheet and the income statement. |
| United Bancorp | B 15 | 67,68 | 32,33 | Note 20 states the parent qualifier on the preceding page. The issuer appears in the running footer. The consolidated page has extra underlying title text in Poppler's text stream. |

The [input manifest](inputs.json) specifies issuer, printed role, unit, two annual columns and two marked accounts. The [preparer](prepare.py) uses the first replication's checks with two issuer anchor adjustments. It permits the company name within a footer line. For a repeated parent qualifier it takes the last matching label on the preceding page, the one directly above the income statement. The cash title, individual periods, scale and account rows remain independently anchored. Original and slice Poppler images agreed on all eight pages. Repeating preparation produced identical slice bytes and private keys.

Both issuers print amounts in thousands. [Key verification](verification.json) covers 16 marked figures across eight rows. All four paired net income positions agree and all four operating cash totals differ. Score sign, value, period, account, physical evidence and reporting scope separately. A successful amount match can coincide with an incorrect boundary.

[Overlap checks](overlap.json) found zero matching issuer CDN IDs, source URLs or original hashes among 30 prior registrations. The slices had zero file, normalized token or thumbnail matches against 303 prior financial inputs, 200 DP inputs and 1,010 ParseBench files. The two families were selected by printed availability. The archives had already been screened for other studies. This sample supports a two-issuer transfer check.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, blake3, curl and Poppler. Run in the repository root with a fresh private WORK directory. Optional originals go in WORK/raw using the filenames from the registration. Keep the originals, slices, exact keys and individual account results private. The reader input consists of WORK/pdfs.

```sh
set -eu
umask 077
P=tools/bench/instance_noteslast11
sha256sum -c "$P/SOURCE.sha256"
python -B "$P/prepare.py" "$WORK"
python -B "$P/verify.py" "$WORK" | cmp - "$P/verification.json"
bash tools/bench/forensic_witness/frozen.sh "$WORK" "$NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
```

For [overlap](overlap.py), use this study's WORK as the candidate directory and add the six slices from the first replication to the same history used in its comparison. The archived audit used cached signatures for older panels and fresh signatures for later ones.
