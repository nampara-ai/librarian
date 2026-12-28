# Two additional banking statements with headerless continuations

The [manifest](inputs.json) specifies previously unused reports from two banks. Retain every signed amount from both pages. Grade by period, physical label, numeric location and signed value. Keep the 200 opening amounts separate from the 49 continuation amounts. Count claims at dash positions independently. A withheld amount counts as missing.

| ID | Entity | Native PDF pages | Years | Opening targets | Opening negatives | Opening dashes | Continuation targets | Continuation negatives | Continuation dashes |
|---|---|---|---|---:|---:|---:|---:|---:|---:|
| v0 | Bankwell Financial Group | 69 and 70 | 2018 to 2016 | 103 | 49 | 14 | 34 | 7 | 2 |
| v1 | First Financial Corporation, Terre Haute | 66 and 67 | 2017 to 2015 | 97 | 48 | 8 | 15 | 2 | 0 |

Bankwell carries three printed financing rows across the break into four further operands and a subtotal. The operating and investing totals also reconcile independently with the financing subtotal and the change in cash. First Financial completes all three operating, investing and financing totals on the opening page. Its continuation starts with net cash movement. A reader can check that movement against all three totals and confirm the resulting cash rollforward.

## Selection and provenance

Searches for annual reports and SEC filings covered bank, real estate and insurance financial statements, including older reports. [Acquisition](acquisition.json) records 222 URLs. The transfer limit was 23 MB. There were 111 HTTP failures, six timeouts and one size refusal. The remaining 104 downloads yielded 19 candidate page breaks. The preliminary screen sought operating, investing or financing text, parenthesized amounts and three years near the start of the first page, followed by a page with cash-related text, multiple numeric groups and no adjacent years near its top. The source preparer reviewed candidate pages without reader output.

Inspection excluded unrelated narrative, statements followed by accounting notes, a previously sampled NexPoint issuer family, and an Anthem report. The Anthem pages had already been transcribed when an issuer review established [the name change to Elevance Health](https://ir.elevancehealth.com/resources/faqs-corporate-actions/default.aspx), a [previously sampled company](../instance_replication/PROTOCOL.md). The final key and all scored targets exclude it. This is a small convenience panel of two native English-language reports from the same industry.

[Overlap screening](overlap.json) found zero normalized token or thumbnail matches against 200 DP files, 1,010 ParseBench files and 258 financial samples including both prior continuation trials in this series. It reused previously computed signatures. Common templates, repeated amounts and shared accounting practices remain possible.

## Independent checks

The [preparation script](prepare.py) reuses the existing physical reference builder. PyMuPDF and Poppler must agree on the transcribed accounts and numeric cells. The page slices must match the source grayscale rendering and physical references. Shared native text errors can survive both libraries. Two builds from cached reports produced identical keys and label boxes.

The [reference verifier](verify.py) checks the 34 decimal identities recorded in [verification.json](verification.json). Each issuer has three annual operating, investing, financing, net movement and closing checks plus two closing-to-opening carry checks. The verifier tests all six permutations of the second page's columns. Moving the full continuation including its subtotals into any of the five other period orders breaks the cash movement equation on each report. For Bankwell each wrong order independently breaks the split financing equation. The reference offsets serve verification alone.

## Replay

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler and curl. Select a fresh private WORK directory outside source control for source files, page slices, references and reader output. The final optional command uses the [earlier comparison directories](../instance_headrep9/PROTOCOL.md) plus HEADREP9 for the eight most recent pairs.

```sh
set -eu
umask 077
F=tools/bench/instance_headlast9
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$PAGES" "$PARALLEL" "$FINALPAGES" "$FRESH" "$REPLICATION" \
  "$FINALFRESH" "$LEADERS" "$HEADER9" "$DOTS9" "$DOTREP9" "$HEADREP9" | cmp - "$F/overlap.json"
```
