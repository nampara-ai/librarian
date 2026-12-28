# K-02 | Which field owns the dash?

Kepler, 28 December 2026. [Reader and sealed inputs](https://github.com/nampara-ai/librarian/commit/30c9ebf14dd0cc945b13481ec8bfcabafe741bc0). [Previous reader](https://github.com/nampara-ai/librarian/commit/359ffd5e7d03b8883186eef26232bf4f6be748ab). Root owns release disposition.

## Recommendation to Root

Keep sign recovery experimental. The [unequal spacing diagnostic](#a-counterexample-that-blocks-release) still produced 16 incorrect negatives, all in unchanged readings. The [split-build trial CLI](REPLAY.md#build-and-parity-record) matched the direct reader on [120 inputs](results/parity.json). Inspect the unchanged amounts alongside the findings. Require source evidence before using any sign in a financial record. A withheld value earns zero recoveries. A unit omission also fails exact spelling. All these commands leave ordinary parsing and the ledger alone.

## Reproducing the report

I ran 8e79d65 and 359ffd5 on all 52 supplied PDF byte streams through the actual Linux CLI. For grids I ran `audit-digits FILE --amounts --cells` and for digit collisions I used the default native `audit-digits FILE`. The PDFium library and local library directory stayed fixed. Every grid grade, emitted spelling, owner and glyph list agreed with the supplied adapter. So did each digit proposal, support count and per-page decisive count. Zero of these grid errors appeared in findings. All were unchanged readings.

| K-02 development grids | Exact | Wrong sign | Withheld |
| --- | ---: | ---: | ---: |
| 8e79d65 | 196 | 24 | 20 |
| 359ffd5 | 204 | 32 | 4 |
| 30c9ebf | 204 | 0 | 36 |

On tight_sparse the progression for four positive positions was withheld, then -24592, -26456, -64523 and -64523, then withheld with four independent heading witnesses. The signed twin keeps all four negatives. Across all 20 sheets, 24 incorrect assignments came through parallel and eight through sequence. All 204 previously correct positions match in every recorded property, including the 16 negatives above inventory tables. The four prior abstentions remain abstentions. See [slot-level evidence](results/controls/) and the [executable checks](controls/verify.py).

The grid rules could skip the single row that proves a mark column can contain a number. Both expected amounts were absent there. Numeric row assembly also discarded text-only headings. The new check preserves heading positions and checks the mark column independently before admitting a parallel or sequence prefix. The same table may continue after a large gap. A separate caption plus two corresponding amount headings and a changed endpoint pattern can support a different section. Equal alternating pitch with no supporting pair of headings also triggers doubt. The [reference](../REFERENCE.md) lists assumptions. The reader uses geometry and glyph classes. It has no issuer, URL, font, amount or heading vocabulary in the decision.

## Independent paired challenge

The [paired generator](challenge/) fixed the numeric row pixels in ten pairs and changed the context. The independent author knew K-02 and had no candidate code or predictions. There are two further unheaded sheets. These are constructed tests.

* All 36 wrong signs on positive amounts became abstentions. All 36 dash placeholders remained unclaimed. The eight ungraded ambiguous positions also became abstentions.
* Genuine negatives fell from 44 to 38. The 266 ordinary and witness numbers stayed exact. Total exact fell from 310 to 304 of 346. See the [joint outcomes](results/paired/summary.json).
* In p08b, a contested mark to the right withheld two independently signed left neighbors, -66811 and -32692. Assembly rejects both adjacent bodies around an unruled contested mark. The dispute index identifies the attempted owner. It does not enumerate every affected neighbor.
* In p10a, four real negatives disappeared. A legend supplies the only distinction between the two layouts. The reader has no semantic legend evidence. The pair remained unresolved. Of 36 polarity reversals, 32 retained the genuine negative and withheld the positive. Four withheld both.

## Unfamiliar print after the freeze

The [US schedules](alternating/) and [Colombian statements](detached/) were transcribed independently before scoring. All ten hosts screened clean in the stated checks. The Colombian collector reused a discovery pool, including an earlier pairing check on the selected INDETUR page. Treat these as newly scored pages. Half the alternating rows came from one US issuer. All wide negative cases came from Colombia. Layout and issuer concentration limit generalization.

For each isolated page, both readers produced identical canonical JSON, including all counters, readings, glyph identities, owners, signs and omissions. This is a transfer tie. The new safeguard has no demonstrated recovery benefit on these pages.

* The US schedules had 248 exact, 42 missing dollar symbols and 83 withheld across 373 numbers. Of 36 positives inside alternating sequences, 10 were exact and 26 withheld. Of 69 positives immediately following a placeholder, 25 were exact and 44 withheld. These sets overlap. Of 13 parenthesized negatives, five were exact, five lost the currency symbol and three were withheld. All 136 dashes stayed empty. Eight reference controls appeared separately and eight had no reading.
* Colombian originals had 197 exact, two missing dollar symbols and 84 withheld across 283 numbers. The altered pages had identical grades. All 56 dashes stayed empty. Detached negatives scored 2/9 at Capilla del Rosario, 5/8 at Wound Clinic, 12/12 at Eusalud, 0/5 at Fundación IDEAL and 20/20 at INDETUR. Total 39/54. All six compact negatives were withheld. Forty-eight bare zeros are included among unsigned controls.
* The [whole-report check](results/public/full-runs.json) covered 125 US pages. Both returned 2,759 readings including 210 signed, with zero additions, losses or changes. All five complete JSON comparisons matched. The five labeled pages are inside that total. Only the transcribed slots have correctness grades.
* Each Colombian arm had 286 readings including 40 signed, with 87 outside labeled regions. Among 180 proposed changes in the damaged arm, 29 were outside. The two builds agree on those claims. Off-label agreement cannot certify correctness. Count an original and its raster-matched mapping intervention once.

[All public grades and inventories](results/public/) include the precise slot outcomes. On these ten pages every emitted labeled number retained its sign and digits. The 44 missing dollar symbols are a separate failure class.

## Why the reader abstained

I replayed the ten original pages with a disposable [trace](diagnostic/stops.patch). All ten reports matched the frozen reader after JSON decoding. [First rejection sites](results/public/first-stops.json) identify the candidate groups that touched each of the 167 empty numeric slots. A rejection can have additional causes downstream.

Every one of the 26 missing alternating positives hit the unresolved neighboring mark check at cells.rs line 1052. Central Florida accounted for eight and Equality New Mexico for 18. Of the 15 missing detached negatives, nine failed final admission, four encountered the unresolved mark check including one split into two groups, and two failed the extra ink check. Every Fundación IDEAL detached negative failed at final admission.

## Mixed digit review

At 8e79d65 the three altered ones were the sole decisive votes for their decoded seven in each turn fixture. At 359ffd5 the actual seven at 360.000010 degrees joined the vote. Support went from 3/3 to 3/4. For each single-font and same-name split-font case the three warnings disappeared. The level cases already included the seven. A reciprocal swap cannot create this particular many-to-one collision.

The frozen default digit audit shows a mixed review entry when the original has an unvetoed example and a unique repeated alternative leads below 4/5. The entry gives both source indices, supports, total and width veto count. Vote grouping still uses the reported font name. An alias can mix multiple PDF objects, so a split indicates uncertainty. A tie receives no entry. The new entry never edits a digit or adds a finding. The width veto still contributes to the denominator.

Across 32 controls, both font arrangements and both orientations show a review record at 2/3 and 3/4 in the damaged cases. All four proposals remain at 4/5. All 16 intact controls remain silent. All 16 prior proposals and their support counts are unchanged. The [regression check](controls/verify.py) enforces the threshold, examples and slot transitions.

## A counterexample that blocks release

I challenged the frozen guard again after scoring. The [spacing probe](controls/gaps.py) repeats one layout across two fonts, three kinds of heading and two widths. Each positive sheet has a genuine negative twin. A legend and labels state which polarity to expect. Each pair's numeric row pixels match. These are dependent diagnostics.

A 40 point increase in the middle gap defeated the equal pitch check. Quarter labels introduce digits, so the caption collector drops the line. Single-letter labels also fail its letter count. With the mark columns empty in other numeric rows there is no competing occupied endpoint. Parallel ownership then signs both positive amounts in each disputed row. Ordinary word headings still blocked those signs. See [all 24 sheets](results/controls/gaps.txt). Each row lists version, fixture, file hash, numeric pixel hash and all eight readings. A question mark means withheld. A final 0 in the fixture name designates four positive amounts next to placeholders. A final 1 designates four genuine negatives.

| Diagnostic | 359ffd5 | 30c9ebf |
| --- | ---: | ---: |
| False signs on 48 positives | 48 | 16 |
| Correct readings of those positives | 0 | 0 |
| Exact genuine negatives out of 48 | 48 | 32 |
| Ordinary amounts exact out of 96 | 96 | 96 |

I kept the reader frozen. The experiment rules out treating absence of a conflicting heading as evidence for a minus. A physical pitch test alone cannot decide these pairs.

### What to do with existing reports

Run `python -B screen.py report.json` with JSON from the cell audit. The [local review list](screen.py) records the page, source list, glyph indices, bounds and rule for every parallel or sequence reading, plus existing disputes and skipped pages. It also detects any accepted reading reusing a disputed glyph. It does not assign polarity. Inspect the PDF before using an amount. Other rules and omissions need their own checks.

The [review counts](results/review.json) put all 16 residual wrong signs and 32 genuine negatives on the list in the spacing test. The ten newly scored pages contributed four such readings, all correct detached negatives. In the five earlier reserve pages, 27 of the 66 exact wide negatives depend on sequence. Those 27 require inspection under this policy. The list also includes 14 other readings there. No accepted amount reused a disputed glyph in the screened runs.

I would split out the mixed-digit visibility work for review and keep sign assignments under source review. Next I would require affirmative evidence for the sign's field, test missing and multi-line headers, and distinguish a right neighbor's contested prefix from a trailing sign on an independently signed left amount. Retire every scored layout here from future holdouts.

## Earlier comparisons

The [reserve replay](results/previous/reserve.json) retains 66/68 wide negatives from the earlier 16/68 to 66/68 development experiment. The full 282-position numeric panel totals 244 exact and 38 withheld. Among 194 adjacent numeric controls, 130 are exact, six omit units and 58 are withheld.

The [prior independent panel](results/previous/aperture.json) remains at 34/38 wide negatives in both arms. Among 276 numeric positions, 181 are exact, two omit units and 93 are withheld including 67 rates. The adjacent 396 controls have 158 exact, 60 missing units and 178 withheld. All 18 isolated JSON comparisons matched. At ACIEM, all 143 readings survived per version including 13 marked negatives and all 85 previously lost neighbors. The damaged page has 140 findings and three unchanged amounts. All 1,831 readings over the four complete reports matched and the same three of 66 pages were skipped.

[Replay instructions](REPLAY.md) cover both historical builds, the trial, the independent panels and the diagnostic patch.

### Digit regression panels

I replayed the [earlier eight-page swaps](../aperture/width/) and [six-page orientation set](../aperture/width/turns/) against both standalone native readers, checking source hashes and every finding. They retain 893 of 1,058 and 396 of 416 exact reversals respectively. Each finding including its location and support agrees. All original pages have zero findings. There are zero wrong or off-target proposals and zero mixed reviews on both arms. These are reciprocal swaps, a different intervention from the K-02 collisions. The [per-page counts](results/digits/) keep the two experiments separate.

Tata page 66 (SHA-256 `9ddd39cd1ce3c8390e5471e1cf801a5cc1bec293ec9ef7073d9274acdb835b9c`) has 137 native digits, 125 sampled, 118 decisive and zero findings or mixed reviews. A pre-width reader also produced zero findings on this Linux host. This establishes local stability. Root's seven false proposals were not reproducible here.
