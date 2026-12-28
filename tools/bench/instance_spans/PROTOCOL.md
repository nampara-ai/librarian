# Unruled grouped heading checks

The [earlier counterexample panel](../forensic_counter/PROTOCOL.md) contained an incorrect assignment. Two words from a caption reached into the first amount column. That added a spurious parent to the path. Another 11 emissions had incomplete paths. The audit reconstructs the centered parent intervals on the full leaf baseline. Each proposed interval must agree with at least one prior reference to its parent. Every retained parent must agree with the proposed grouping. To move an accidental first-column suffix into context, its words must form the end of a single continuous line extending across the stub margin. The unit must stay unchanged.

The [36-page development rerun](counter-results.json) matched 984 of 1,260 targets. The prior result was 954 of 1,260. The four changed pages repaired one wrong owner and 11 incomplete paths and released 18 additional claims from a withheld schedule. All 984 emitted amounts now have exact ownership, sign and printed word evidence. The reader left 276 unclaimed. [Eight other authored panels](controls.json) covering 326 documents had zero projection changes.

## Independent geometry interventions

The two [payroll pages](schedules.py) have seven stationary numeric columns. Their parent widths change from 4/1/2 to 2/3/2. V1 required agreement with existing parents before it applied the caption check. The first page had a clipped caption in place of the first parent and a second leaf still pointed at its correct parent. This exposed a failure in the original veto order. The [first test](payroll-first.json) remained at 83/116, including nine wrong owners and 24 incomplete paths. V2 checks caption continuity first. The [development replay](payroll-replay.json) reached 116/116. The [guard mutations](caption.json) preserve the source amounts and context and check idempotence. A detached top caption, conflicting department, moved parent or contradictory unit each caused the proposed repair to be refused.

After freezing V2, the [utility pair](utility.py) moved the parent boundary between 2/4 and 4/2 over six columns, changed typography and spacing and used centered parenthesized credits. Both arms matched [110/110](utility.json). This shows preservation on these pages. The underlying reader already had complete assignments.

A separate [mutation test](probes.py) erased each nonempty subset of existing parent references on these two utility pages. Every one of the 88 damaged projections that retained at least one reference to each parent recovered the complete original paths, amounts and provenance. The remaining 38 projections stayed unchanged. A further 12 projections contained conflicting parent references. Each vetoed the proposed repair. The [counts](mutations.json) describe controlled interventions on two related authored pages. All of these tests use native PDFs. The number of interventions gives no estimate of performance on unseen publishers.

## Reproduction

Use Python 3.12, ReportLab 4.4.10 and blake3 1.0.12. Run from the checkout root using an empty private WORK directory and the same native tools as the [arbitration study](../../../review/records/arbitration/README.md). Generated PDFs, keys, layouts and projections remain private. Input and result fingerprints include layout timing fields and can differ across parses.

```sh
set -eu
umask 077
S=tools/bench/instance_spans
A=tools/bench/forensic_arbiter
sha256sum -c "$S/SOURCE.sha256"
for study in schedules utility; do
    data="$WORK/$study"
    python -B "$S/$study.py" "$data"
    "$PARSER" --library "$WORK/library" parse "$data/pdfs" --words --plain --furniture \
        --jobs 2 --pdfium "$PDFIUM" --json --create-output -o "$data/layouts" >"$data/parse.log"
    python -B "$A/run.py" "$data/layouts" "$data/pdfs" "$data/run" "$RECORDS" >"$data/run.json"
    python -B "$A/certify.py" "$data/run" "$data/layouts" "$data/pdfs" >"$data/cert.json"
    python -B "$S/measure.py" "$data/layouts" "$data/run/checked" --keyfile "$data/key.json"
done
python -B "$S/caption.py" "$WORK/schedules/layouts" "$WORK/schedules/run/checked" "$WORK/schedules/key.json"
python -B "$S/probes.py" "$WORK/utility/layouts" "$WORK/utility/run/checked" "$WORK/utility/key.json"
```

For the earlier control panels, run the same measure.py with the existing layouts directory and checked reports directory as the two arguments. To reproduce the scored counterexample run, append --export with a new private output directory and pass that directory to the original forensic_counter/score.py. Reader hashes identify both versions in the payroll receipts.
