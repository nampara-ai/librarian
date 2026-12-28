# Development replay on wrapped accounts

The first check examined native Fast records before any research corrections. There were 38 printed account locations in the corrected view absent from the input on five exposed panels. The frozen absence detector flagged 38 places. One flag covered the last line of a two-line account. Full source word agreement was 37/38.

On finalfresh z002 the first line ended at x307. The leader dots at the right edge of the next line ended at x316. The first word of that next line needed about 16 units. Nine units remained on the first line. Both lines started near x63 with matching font size and a baseline gap of about 1.1 em. The optional wrapper preserves the suffix and adds the combined name to the list of unresolved accounts. This raises full label agreement to 38/38, with all 95 amount groups present at the matching locations. Each name independently blocks an unqualified lookup. The wrapper supplies zero values.

A second pass erased every row and every table before detection. The same documents contributed 831 target locations, including the original 38. The frozen reader matched 827 full labels. Three additional misses on dotrep9 came from the date veto. Beginning and ending balances can contain “fiscal year” in the account name. A line for unpaid capital expenditures can carry “as of year end” inside the name. A separate check accepts a review location with at least two alphabetic words preceding the date expression, a terminal dot leader, native text, and a complete numeric run aligned with two nearby previously detected lines. The check refuses date-first captions, numeric dates, bare four-digit figures, and conflicting column assignments. Both checks preserve every existing review guard.

The combined replay matched 831/831 label spans and found the 2,185 corresponding printed amount groups. All 773 established bare lookups still answered identically on intact inputs. Both negative pages remained clear. Five planted collisions on erased inputs required explicit addresses. Each explicit answer remained unchanged. Two of the five probes repeated on the native omission.

These are development results against corrected FB-03 source word IDs on exposed panels. The first count includes finalfresh, receiptconfirm, dots9, dotrep9 and second11. Two negative controls belong to second11. The two arms overlap. Baseline groups are compared by containment, including any leading currency tokens. A location can include other printed groups such as dash placeholders. Marks, currency, date, owner and admissibility of any returned value retain their existing independent checks. The physical continuation inference can also fit a separate section heading. This is why the gate records a possible collision and requires an address. Independent issuer validation is outstanding.

## Reproduction

Set up the existing FB-03 Python dependencies and the native run directories described in the main report. Each directory below contains layouts and result. The negative directory is the separate two-page control run. Run from the repository root.

```sh
python -B tools/bench/forensic_recovery11/test_wrap.py
python -B tools/bench/forensic_recovery11/wrap_trial.py \
    finalfresh="$FINALFRESH" receiptconfirm="$CONFIRM" \
    dots9="$DOTS" dotrep9="$DOTREP" second11="$SECOND" negative="$NEGATIVE"
python -I -S tools/bench/forensic_recovery11/check_panels.py
```

The trial verifies every input index against the native projection and every corrected index against the saved study output. Both detection arms run before the corrected index is built. The offline check reconstructs the aggregates in [wrap.json](wrap.json) and checks reader, wrapper and script digests.
