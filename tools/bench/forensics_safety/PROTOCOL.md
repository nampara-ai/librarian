# Two-level signed statements

This prospective transfer panel evaluates withholding on unseen native
statements. Freeze the policy and reader arms before opening predictions.
The source key has SHA-256
`7f658a2713a6e5fb98b3bdf8ae3cb3e4e8f2b5d8df0a8343c93b32cb0b463438`.
Two independent generations reproduced the key including PDF fingerprints.
PyMuPDF checks the printed tokens against the authored slot positions.

Three fictitious schedules use grouped comparative columns. Rail margins
combine two territories with quarterly columns. Agency balances combine
two years with three media categories. Hotel results combine three sites
with plan and actual columns. Each child label repeats under every parent.
Positions, numeric padding, body fonts, stub labels and row counts vary.

Each schedule has two matched appearances. One uses boxed cells and
spanning headers. The other keeps the parent underlines and header rule.
Four sign presentations preserve the posted magnitudes. Positive keeps
every amount positive. Enclosed uses attached parentheses. Mixed uses
detached leading or trailing minuses. Detached uses separate parentheses.
Dash markers occupy distinct account positions alongside numeric values.
A blank or dash represents an unavailable amount.

There are 24 pages with 648 amounts including 126 negatives, 522 positives,
96 dash positions and 24 blanks. Eight related cases per schedule share
underlying data. Keep all 24 pages, including failures. These controlled
variations cannot establish real-world risk or prevalence.

## Decision criteria

The [previous sign endpoints](../forensics_sign_check/PROTOCOL.md)
apply unchanged. The scoring wrapper uses the same logic as the
[sparse transfer](../forensics_audit/score.py) with a distinct source lock.
Full ownership requires the parent and child as ordered levels, the stub,
the complete source set including sign words and the actual signed decimal.
The primary count is strict_exact. Use the same denominators across policies.
Compare absolute exact counts, negative coverage, positive false inversions,
numeric-core omissions, claims with no usable numeric location, and total
emissions. A withdrawn value still contributes to the target count. A null
value earns zero exact credit. Separate correct values lost to withholding
from wrong-polarity claims prevented if paired attribution is available.
The aggregate scores alone establish net differences. They cannot identify
which particular facts changed between arms.

## Replay

Run from the repository root using Python 3.12, ReportLab 4.4.10,
PyMuPDF 1.26.6 and blake3 1.0.12. Use fresh private directories.

```sh
umask 077
TEST=tools/bench/forensics_safety
sha256sum -c "$TEST/SOURCE.sha256"
python -B "$TEST/make.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Use the [financial reader contract](../forensics_blind/PROTOCOL.md) for
one matching per-stem JSON in REPORTS. Keep individual predictions and
all source data private. Retain the aggregate JSON for each arm.

```sh
python -B "$TEST/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
