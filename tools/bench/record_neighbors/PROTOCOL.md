# Review scope on adjacent settlement tables

This prospective follow-up tests whether a warning on one table identifies erroneous assignments on another table on the same page. Freeze the reader, generator, input digests, audit and policies before opening results. The earlier crossed ledger test motivated the hypothesis. This suite uses a new design family with the same drawing library, source evaluator and some of the same drawing commands. It measures synthetic transfer within that environment.

## Design

Each of 12 positive layouts places separate seven-row gallery and workshop accounts on one page. Stubs and group titles differ. Amounts repeat across panels, include signed cents and use two negative conventions. Columns repeat years under different groups. The second schedule is aligned and full, offset and single-level, or aligned with blank cells. The schedules sit side by side or vertically at a distance of 14 or 136 points. A framed prose memo provides a negative control. Repeat all 13 layouts as stroked rectangles, grouped filled rules and strokes trimmed at the ends. There are 39 PDF files with 72 intended tables, three negative pages and 1,908 amount targets. The renderings share 636 underlying amounts counted by source position within each design. They are correlated.

The generator verifies reference occupancy, signed cents, complete group paths, ideal source assignments and the placement of PDF words. The lock covers all script digests and the truth manifest including each PDF hash. The common runner checks the fresh native parse receipt, source and layout identity, word accounting and model use. See the [source scoring rules](../record_challenge/PROTOCOL.md).

## Decision rule

Apply two policies to the same reported figures. A table hold withholds tables having a nonempty review array. A page hold withholds all tables on a page with at least one such warning. Both policies withhold the audit group named has_warning. Both release no_warning_on_page. The page hold also withholds sibling_only.

Count wrong owners in sibling_only as the primary outcome. A positive count reproduces the failure. Zero with no sibling-only exposure gives no evidence about that condition. Count exact targets withheld by the wider hold as its cost. Report incomplete, wrong-value and untraced released claims separately. Count omissions, absent tables and detections on negative controls from the full run irrespective of policy. Report the number of exact released targets divided by all 1,908 targets for coverage. For precision divide exact released targets by all released figures, including untraced figures. This ratio requires one claim per traced target and one target per traced claim. Check for duplicate or mixed claims and matching totals before reporting it. Zero releases leave precision undefined. Stop on attribution failure. Keep all outcomes including zero gains.

## Replay

Use the [crossed test dependencies](../record_challenge/PROTOCOL.md). Run in this directory with PRIVATE set to a private parent directory and a fresh run path. Keep generated PDFs, text, source coordinates and individual results outside the checkout.

```sh
umask 077
python -B neighbors.py --work "$PRIVATE/run" --pdfium "$PDFIUM" \
  --arm rootplus="$ROOTPLUS" --arm candidate="$CANDIDATE"
python -B ../record_challenge/review_audit.py "$PRIVATE/run" "$PRIVATE/run/corpus" > "$PRIVATE/audit.json"
```

For preflight, run neighbors.py with the work option alone in a separate fresh directory. The aggregate files are run/report.json and audit.json. Parse time is diagnostic. These controls do not validate unattended posting on customer material.
