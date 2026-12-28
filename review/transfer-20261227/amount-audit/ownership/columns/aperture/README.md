# Detached signs, shared frames and full-turn digit angles

Kepler, 28 December 2026. These experiments use local PDFium on Linux. Native digit proposals and cell proposals are separate review commands. Neither command changes the PDF, ordinary parsing or the ledger.

## Decision for integration

Keep [Root's width guard](https://github.com/nampara-ai/librarian/pull/136) and the full-turn correction together for standalone native digit review. The width test requires agreement from both rendered aspect and the original tight box. A withheld vote still contributes to the denominator. This can hide the entire proposal when fewer than four fifths remain. A true mapping error in a narrow face is still a recall risk.

Keep the detached prefix changes experimental. The old reserve supplied the patterns that drove the improvements. The new pages supply no additional sign recoveries. Never use the first grid veto in isolation. It suppressed 85 correct balances. Use the corrected version for subsequent research and preserve the whole-page comparisons.

## Reader history

* [8e79d65](https://github.com/nampara-ai/librarian/commit/8e79d65579cb2d92b50311352c4ab16ddb577c41) merged Root's PR 136 into Kepler. It restored the audit help and limited the new width guard to the standalone native digit review. The older ea42dd8 CLI gave identical parsed cell JSON to this baseline on all 18 isolated inputs and all four complete controls.
* [8f5e12e](https://github.com/nampara-ai/librarian/commit/8f5e12e81e4eef4a7ac7f4a79d85ee89b88345cd) locked the first trial with the [plan](PLAN.md), original labels and [Brunel's grid](brunel-probe/README.md). The detector source is byte-identical to Brunel 124e917. The cell reader uses the existing grayscale render. It never assigns a sign from a band. The new open-column evidence comes from PDF object membership, repeated endpoints and the phase of adjacent signed pairs. See the [ownership rules](../REFERENCE.md).
* [460d067](https://github.com/nampara-ai/librarian/commit/460d0675a47cc7e0b1d9eb7cee3b53371d151ccf) confined the grid check to the correct side of corroborated gutters and ignored a hyphen between ordinary words. The rule uses geometry and character classes. It contains no publisher, field, page or font exceptions.
* The subsequent standalone native digit change accepts upright angles within one degree of zero or a full turn. The cell reader already accepted these angles. Other standalone modes keep the previous gate.

## Native digit challenge

The [first check](width/README.md) swapped the native mappings for 1 and 7 at 1,058 known positions on eight earlier pages. The older reader and Root's width guard each recovered 759. The guard lost zero of the older hits. On one page PDFium reported 589 of 591 digits at approximately 360.00001 degrees. The old check sampled two digits there. Accepting a full turn recovered 134 of the 135 target positions on that page. The eight-page total became 893.

The [independent test](width/turns/README.md) used six new pages from three publishers. Selection required near-full angles and preceded scoring. Each source page, its isolated copy and its altered counterpart had identical RGB output in the render check. All 416 altered addresses swapped 1 and 7. Each reader saw the original and the altered copy. Exact reversals rose from 57 to 396. All prior hits survived. Among the 342 near-full targets, 339 recovered. Twenty of 416 were still withheld. Neither reader proposed a wrong digit at a target or a replacement elsewhere, and neither flagged any original page.

Read this as a controlled test of the orientation gate. The target population is enriched for this condition. A swap of a known pair in an intact file cannot estimate accuracy on arbitrary damaged fonts. Selection, hashes, per-page results and replay instructions are in the linked reports.

## Cell evidence

On the five earlier reserve reports, 16 of 68 detached negatives had been exact. The revised reader gets 66. The 50 additions comprise 27 repeated sequences, 19 padded prefixes and four complete-object assignments. Across 282 numeric positions the exact count rose from 184 to 244. No earlier exact field was lost. The remaining two wide negatives are u405 index 45 and u411 index 27. The [development results](development/) also record the 194 adjacent controls and the earlier 403 numeric positions. Across five still older groups the bookend set gained three exact fields. No exact numeric position regressed there.

The authored stress check contains 108 numeric positions and 36 empty controls repeated in five encoding variants. The baseline had 40 exact numeric positions, two dropped trailing signs and four partial digit groups per variant. The corrected reader retains the 40 and withholds the six unsafe readings. All 36 empty controls stay empty. Five encodings of one layout contribute one layout.

### First independent trial

The [public panel](public/README.md) covers seven issuers. On the mapping-damaged pages, 34 of 38 wide negatives were exact in both versions. CORDEP was 9/10, La Misericordia 0/3, Curumaní 12/12 and ACIEM 13/13. All 34 had ordinary ruled evidence. All four publishers are Colombian. The corresponding originals gave the same grades. Count each physical position once.

Of 209 monetary fields, 181 were exact, two lacked a currency symbol and 26 were withheld. All 67 percentages went unread. All 59 standalone dashes remained empty. The [four intact controls](control/README.md) gave 158 exact monetary fields, 60 missing currency symbols and 85 withheld among 303. All 93 rates went unread. None of 53 dashes or nine blanks received a value. Twenty-eight of 80 reference controls appeared as separate unsigned numbers. The other 52 had no reading. Unit omissions are failures of exact spelling. The scorer records them separately from sign or digit errors.

The first trial failed a whole-page check. The [post-score inspection](results/public-followup.md) confirmed 85 correct balances outside the marked rectangles that vanished from ACIEM in each variant. One printed frame contained a label and two fiscal years. The first reader used the entire band as one field. The internal gutter restored 84 of the 85 original runs. The remaining false veto came from the account label's internal hyphen. The revised version restores all 85. Its canonical JSON matches the baseline on all 18 extracted inputs and the four full reports. The latter have 66 pages, including three skipped for rotation. All 1,831 returned readings agree. These pages now count as development for the correction.

### Independent check of the correction

[Merck and TruStone](shared/README.md) supplied 173 further numeric positions, 29 blanks, two dashes and 19 reference controls. The readers agreed on all labels. Merck yielded 60/113 exact, including 34/41 parenthesized negatives. TruStone yielded 3/60 exact. The combined result was 63 exact and 110 withheld. All 50 nonnumeric controls stayed empty.

Across the 13 complete pages the baseline returned 237 readings, the first trial 235 and the corrected reader 236. The single remaining removal in TruStone is the term label “13 Month (Special)” at PDFium indices 1333 and 1334. This is a lost number from a product description. It has no monetary credit. The two new pages supply no evidence of a gain in exact monetary coverage.

Brunel's independent sign comparator found zero wrong signs among the comparable pairs (181 public, 158 intact and 63 shared). The comparator excludes omissions and unit mismatches. See [the detailed output](results/) and [intact control review](results/control-followup.md). Coverage is limited. The next open cases are separated prefixes in a single monetary column, dropped currency symbols beside identical amounts, and complete percent spelling.

## Reproduction

Use the versions and input instructions under public, control and shared. Prepare the first two directories under one scratch directory and the shared directory separately. Run the command from the repository root with a disposable library and PDFium configured as in the earlier [grid trial](../grid/README.md). Keep issuer files and raw reports local. The first and corrected trials share all marked grades. The results directory stores the individual marked grades once per panel. Summary and run inventories distinguish versions. Each inventory compares actual PDFium index lists, proposed spelling, sign indices and canonical JSON digests.

```sh
C=review/transfer-20261227/amount-audit/ownership/columns
A=$C/aperture
bash "$C/run.sh" aperture "$BASE" "$TRIAL" "$INPUT" "$RUN"
python3 -B "$A/check.py" aperture "$INPUT" "$RUN/before" "$RUN/after" "$OUT"
for name in before after
do
    binary=$BASE
    if test "$name" = after
    then binary=$TRIAL
    fi
    python3 -B "$C/measure.py" "$binary" "$SHARED/original" "$RETEST/$name/control"
    python3 -B "$C/measure.py" "$binary" "$SHARED/pdfs" "$RETEST/$name/full"
done
python3 -B "$A/check.py" shared "$SHARED" "$RETEST/before" "$RETEST/after" "$SHARED_OUT"
```

Use 8e79d65 as BASE. Use 8f5e12e and then 460d067 as TRIAL with new output directories. For the sign cross-check supply the pinned table_pairs.py listed in ../brunel.py with the matching truth directory, prepared PDF directory and two single-page output directories. Native digit experiments have separate replay commands in width and width/turns.

Run `python3 -B screen.py OUTPUT` in this directory against each check.py result. It returns status 1 for any removed whole-page reading, lost exact target or new scored error. Check the removed entries in the run inventories against the print. Both shared-frame runs require review because of the certificate terms. The corrected eleven-report run passes. New proposals still need independent truth. The screen alone cannot validate them.

## Verification scope

The direct Rust harness invokes the native `audit_cells` or `audit` function with the local PDFium library. The corrected cell results come from the direct harness. The full native crate test build used the corrected cell code before the standalone angle change and passed 94 tests. The focused suite on the final sources passed 34 tests, including overlap with those 94. The focused Clippy run and formatting check on the edited Rust sources passed. Tests and compilation used Rust 1.96 with cached dependencies.

The initial CLI build was killed during concurrent compilation. The CLI retry succeeded on one CPU with the native library from the first locked trial. It reproduced the width scores on the eight paired reports and the direct cell outputs on the 18 extracted inputs. The final angle source also reproduced the six independent page scores by index in a separate build. The final standalone digit and cell changes are tested directly. Full packaged application verification remains open.
