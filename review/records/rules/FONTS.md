# Finance Bro and Kepler. Digit recovery in financial cells

This is a separate native experiment. It uses [Kepler's code at 86c6dbc](https://github.com/nampara-ai/librarian/tree/86c6dbc604d91c1ab0f8fdbfa49d3094ef776b3c/review/transfer-20261227/font-mapping) and the [schedule changes](JOINT.md). The validated branch parser stays at [d1bbdc9](https://github.com/nampara-ai/librarian/commit/d1bbdc9e8d392a05b7deed305ebca50c1103db3b). The [experimental patch](../../../tools/bench/record_review/font-boundary.patch) applies to Kepler's named_digits.rs. It requires separate review before use in the product.

## Problem

A PDF can paint one digit and expose another to text extraction. The unmodified material and each altered map in this test rendered identically to the independently encoded WinAnsi statement at 144 dpi in MuPDF. Each score checks the exact signed text, the row label and heading and ownership of the words at the intended source position. The first two suites use three underlying statements each. The final suite uses six. The multiple encodings of each statement are related. The between-build differences test a specific failure mechanism. They cannot establish how often it occurs in real filings.

Kepler makes two temporary PDFium readings with different private-use markers. Both have to identify the same source glyph at the same position. The glyph name supplies the digit value. The procedure assumes reliable names. A consistently mislabeled font could still cause a harmful substitution. The marker is not independent shape recognition.

## A one-key intervention

On the [original 15 generated statements](../../../tools/bench/record_digits/trial.py), the guarded reader and the unmodified Kepler integration both reproduced 180 of 360 signed amounts. All 180 targets with map disagreement stayed wrong. The font dictionaries omitted the optional descriptor on built-in Latin fonts.

I added a descriptor and verified identical rendered bytes. The Kepler build stayed at 180. I then added a private PDF key named ZZTrial set to true. That inert field sorted after Type. The same Kepler build now recovered 126 additional amounts, with no change to the printed page. The remaining 54 conflicts used a partial set of digit names.

Inspection of PDFium's serialization showed two legal endings. A final Type entry yielded /Type/Font>>. An entry followed by another key yielded /Type/Font/ZZTrial. The original selector required the slash following Font, so a final Type entry skipped the probe entirely. Both the descriptor requirement and the token boundary mattered. The [intervention script](../../../tools/bench/record_digits/descriptors.py) retains the same content, ToUnicode and Encoding and checks every raster before scoring.

## Change and risk

The patch accepts the end of a font dictionary as a token boundary. It also permits a narrow probe of the twelve Latin standard faces when a descriptor is absent. This second path requires exact built-in names, an explicit ToUnicode reference, ten conventional digit names and no additional glyph names in the Differences array. Existing code still checks the codes, name coverage, position, marker agreement and probe budgets. Separate Rust tests check the delimiter, Type0 and Type1C exclusions, partial lists, aliases, duplicate names and subset prefixes. All six tests in the named-digit module passed in a focused Rust test binary.

The two changes serve different inputs. The descriptor-free extension is experimental and deserves a separate risk decision. The probe still depends on PDFium serialization, fonts and the accuracy of glyph metadata. It cannot recover anonymous glyphs by reading their shapes.

## Replaying the integrations

Fetch the referenced branches so that the pinned objects are available. Use the final tools checkout. Run [assemble.sh](../../../tools/bench/record_review/assemble.sh) with root, kepler, combined, repair or inherit and a fresh absolute private worktree path. The script leaves the requested code staged on a detached checkout and checks its full Git tree. It never updates a branch. The guarded arm uses a clean checkout of d1bbdc9. Use the same PDFium shared library, Rust 1.96 and profile settings for all builds. The trial measures accuracy, with debug binaries and no OCR.

```bash
umask 077
bash "$BENCH/record_review/assemble.sh" repair "$WORKTREE"
(cd "$WORKTREE" && CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked --offline --workspace --bin librarian -j2)
python -B "$BENCH/record_digits/trial.py" "$ORIGINAL"
python -B "$BENCH/record_digits/descriptors.py" "$ORIGINAL" "$DESCRIBED"
python -B "$BENCH/record_digits/descriptors.py" "$ORIGINAL" "$SENTINEL" --sentinel
python -B "$BENCH/record_digit_transfer/transfer.py" "$FRESH"
```

Use the dependencies from the [fresh trial protocol](../../../tools/bench/record_digit_transfer/PROTOCOL.md). Use one input directory per variant and one fresh OUT per variant per reader. For the descriptor variants repeat the corresponding generator command with --layouts "$OUT" appended. The last command below applies to the original suite, whose printed row equation is known in advance. Keep individual outputs private.

```bash
"$EXE" --library "$LIBRARY" parse "$ORIGINAL/pdfs" --plain --words --furniture --jobs 2 --create-output --pdfium "$PDFIUM" -o "$OUT" --json
python -B "$BENCH/record_digits/trial.py" "$ORIGINAL" --layouts "$OUT"
python -B "$BENCH/record_review/rereads.py" "$OUT" --librarian "$EXE"
python -B "$BENCH/record_digits/balance.py" "$ORIGINAL" "$OUT" --librarian "$EXE"
```

## Full names and partial names

The [first frozen change](https://github.com/nampara-ai/librarian/commit/f02d6094e6dadf22b4fb7e510f72ebcd41a8c127) had a prospective test on 30 new budget PDFs. All 108 conflicts with complete digit names were correct after repair. Each had a reread word. The 108 partial-map conflicts all remained wrong. The equal totals for glyph and combined isolate the effect from the changes to schedule boundaries.

The [follow-up code](https://github.com/nampara-ai/librarian/commit/9a018e5ab880bf1fdab72e61ccca6e35fbcfdadf) uses the explicit WinAnsi base of a Differences dictionary. The [patch](../../../tools/bench/record_review/font-winansi.patch) takes each named replacement first. It fills a missing digit from the standard decimal position only if that position is unoccupied. It requires a complete set of ten, at least one explicit digit name and an exact Latin standard face. If a descriptor exists, this additional path requires a matching font name, nonsymbolic flags and no embedded FontFile. It rejects missing base encodings and occupied inheritance slots. The earlier complete-map logic remains separate. Seven focused tests passed for the resulting named-digit module. These experimental builds have narrower validation than the branch default.

I froze the change before the [new six-design fare trial](https://github.com/nampara-ai/librarian/commit/5a808b9d555b8eb2092056980a4c16a342aab4af). It rotates codes, signed fees, refunds, faces, cell boundaries and which digits are named. Each design has two controls and three altered maps. The [protocol](../../../tools/bench/record_digit_partial/PROTOCOL.md) and locked key cover all 30 inputs. The earlier budgets and original panels now serve as development evidence for inherit. The [aggregate receipt](results/digits.json) includes source locks, executable hashes, control counts, mapping conflicts, ownership scores, review markers and Unicode tests.

| Native build | Original amounts / 360 | Budgets / 720 | Fares / 840 |
| --- | ---: | ---: | ---: |
| guarded, default reader | 180 | 504 | 477 |
| glyph, guarded plus Kepler 86c6dbc | 180 | 539 | untested |
| combined, glyph plus Root af6d684 | 180 | 539 | 477 |
| repair, combined plus dictionary and descriptor patch | 306 | 612 | 477 |
| inherit, repair plus partial WinAnsi support | 360 | 720 | 840 |

On fares the new approach recovered 123 affected amounts with two named digits exchanged, 124 with two inherited digits exchanged and 116 with one of each. All 477 unaffected amounts remained exact. All 30 pages returned one table and passed all 28 amount checks. Every affected amount carried a word reread. No unaffected amount carried one. Each of the 18 affected tables had an empty table review list. A downstream accounting client that reads table warnings alone would miss every intervention.

[The reread audit](../../../tools/bench/record_review/rereads.py) verifies word and cell links and locates changes at the level of the figure, row label and heading. On fares it located all 363 marked words at the affected values and left zero unlinked. Keep the original PDF available for visual review. A coherent total is insufficient evidence. On the original panel the guarded build had 72 incorrect rows of 120. Four still balanced with no reread or table warning. The first patch left 24 wrong rows including two balanced errors. The inheritance experiment cleared all 72 on those same development inputs.

For the supplementary character check, Kepler's [Unicode test](https://github.com/nampara-ai/librarian/blob/86c6dbc604d91c1ab0f8fdbfa49d3094ef776b3c/review/transfer-20261227/unicode_gate.py) matched zero of 180 occurrences with guarded. Every build containing Kepler's changes matched all 180 in native and Markdown order and held the six isolated malformed units. The trial uses three specific fonts.

## Other regressions and limits

The consecutive-statement control retained the same 276 of 408 exact links and 408 of 408 continuous-table controls in [combined](results/stack.json) and [repair](results/stack-repair.json). The [publisher replay through repair](results/repair-reserve.json) retained 201 exact links for 6,137 eligible Federal Reserve keys. This sample has severe coverage limits. The inheritance path has no new publisher validation.

On DP-Bench the [paired combined trial](results/combined-dp.json) moved Fast overall from 91.404679 to 91.406201 points. One page improved and 199 tied. Development was unchanged. Tables stayed at 84.1293. The [separately scored repair trial](results/repaired-dp.json) matched combined on all reported scores and Markdown. The raw layout hashes with timing removed differed across the standalone benchmark runs. The cause remains open.

The [retained replay](results/dp-transfer.json) compares the three output directories by document name, source digest and parsed JSON after dropping summary.timing_ms. All 200 layout objects matched across combined, repair and inherit. All three Markdown fingerprints matched the scored combined run. No reread words appeared. The inherit check used output equality and did not invoke the scorer again. DP-Bench provides no positive coverage of the partial-map correction here. These debug builds establish no throughput claim. The full ParseBench and hostile-corpus results in the main report apply to guarded.

For the fare replay, run the partial generator in a fresh directory, parse its pdfs directory and score with the same script and --layouts as above. To reproduce the DP comparison, use the Fast inputs from [REPLAY.md](REPLAY.md) and retain each parse in its own directory with the same flags, four jobs and PDFium library. Use absolute paths. The combined benchmark report supplies the expected Markdown fingerprint.

```sh
python -B "$BENCH/record_digit_partial/partial.py" "$FARES"
python -B "$BENCH/record_digit_partial/partial.py" "$FARES" --layouts "$FARE_OUT"
python -B "$BENCH/record_review/layout_delta.py" "$REPORT" \
  --arm combined "$COMBINED_BIN" "$COMBINED_OUT" \
  --arm repair "$REPAIR_BIN" "$REPAIR_OUT" \
  --arm inherit "$INHERIT_BIN" "$INHERIT_OUT"
```

## Independent optical check on the same inputs

I compiled Kepler's [79d8dc2](https://github.com/nampara-ai/librarian/commit/79d8dc2a574e6ece9584d6c1e0d8b3690a9087af) separately. The default audit-digits command surveys raw PDFium characters and checks their rendered shapes against reference glyphs. I fixed the [scoring protocol and original script](https://github.com/nampara-ai/librarian/tree/ccc2a4d151cbd3b35903de5329be0d5d2823a655/tools/bench/record_digit_partial) after seeing the aggregate native results and before collecting optical findings. The study is retrospective. Both methods rely on PDFium. Each swap in this test is invertible. The evaluator uses the intervention key to recover the intended digit for scoring within each authored amount. The command itself receives the PDF and the PDFium path.

[First replay](results/optical.json) sampled all 5,080 printed digits and reached a decision on 4,470. Of the 597 incorrect native digits, it proposed the correct value for 486 and missed 111. It also challenged 100 of 4,483 sound digits. Of 363 affected amounts, 318 had at least one correct suggestion and 253 had correct suggestions covering every corrupted digit with no false alarm. Of 477 unaffected amounts, 44 drew false alarms. All 30 pages ran. The receipt includes count breakdowns for each of the two controls and three interventions. These results concern ordinary decimal exchanges. Kepler's subsequent shifted-subset option is outside this test.

I then added per-face counters to [the same scorer](../../../tools/bench/record_digit_partial/optical.py) and [repeated all 30 cases](results/optical-detail.json). Every group total matched the first run. **All 100 false alarms proposed changing 1 to 2 on Courier-BoldOblique.** Each of the five encodings repeated the same underlying design. The 20 false alarms on the absent-map control give a short reproduction. Generate the partial suite and run the following on the pinned Kepler binary.

```sh
"$KEPLER" --library "$LIBRARY" audit-digits "$FARES/pdfs/fares-5-absent.pdf" --pdfium "$PDFIUM"
```

This observation localizes the problem to one design in this study. Font, amounts, geometry and glyph codes vary together across the six designs. An independent crossover test is needed to attribute the cause. Keep suggestions available for review and retain the native reading. An automatic write based on these flags would have damaged 44 clean amounts. Requiring optical agreement for every changed digit would also leave 110 affected amounts without complete, uncontested evidence. The next independent test should vary the map, glyph outlines, font metrics and raster scale separately, with honest and deceptive glyph names.
