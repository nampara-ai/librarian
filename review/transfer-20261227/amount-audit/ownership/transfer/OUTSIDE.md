# Post hoc review of the five altered public pages

The five CLI files contain 312 findings. By the frozen center test, 259 fall outside the labeled rectangles. Their 2,631 selected PDFium characters agree with the damaged input and the proposed text agrees with the intact source at the same indices. The 603 edits exactly cover the differences among those indices. Member centers agree within 0.01 point. The same checks pass for 53 findings inside the original labels. This tests selected character fidelity. A missing sign has no selected index.

## Visual adjudication

IDs below are zero-based finding positions in the original CLI arrays. I checked page layouts, signed-looking runs and unsigned neighbors with the source pages rendered at 1.5x, then magnified suspicious regions at 4x.

* **Ten unsigned proposals omit a visible minus outside the labels.** On p355 finding 9, the March amount 66.337.455.694 has a minus on the line above inside the same ruled cell (index 287). Its detailed table repeats the negative below. Findings 58 through 66 miss all nine signs before dollar symbols in the three detail tables. In all ten cases the sign remains a damaged W after the proposed character edits. These are incomplete repairs of existing damage.
* **Two original labels omit a minus.** On p054 findings 85 and 89 the final column prints a minus above each amount inside its ruled cell. Indices 2258 and 2347 sit above targets 12 and 13. Reading the full cells gives `-3.144.487,91` and `-16.456,97`. The adjacent aggregate column carries the same negatives. The first also agrees with consolidated income less expenses. Both frozen passes fail a sign-aware recheck. Across both pages the clean output also reports all twelve readings as unsigned at the same indices under unchanged. The clean sources receive no edit.
* **Some proposals have a different role.** Among 37 signed-looking outside proposals, three are date fragments (p162 finding 0 and p355 findings 0 and 1). Eight are parenthesized note references in p162's NOTA column (6, 17, 21, 31, 54, 66, 74, 83). Seven additional p162 figures in Código are account codes. Their punctuation matches the source.
* **Neighbor checks.** The surplus dashes in the estimated boxes for p162 finding 71 and p153 findings 11 and 12 sit on the next row. On p355 the relative change `-38,20` and adjacent positive percentages agree with the print. The reviewed separators showed no additional damage.

## Reproduce

From this directory, supply the prepared public pairs and the matching CLI JSON directory with one file per ID. The last two paths are optional outputs. A sibling directory named `original` next to the altered JSON directory enables the clean reading comparison. The run used pypdfium2 5.13.0, PDFium 153.0.7999.0 and PyMuPDF 1.26.6.

```sh
python outside.py public/truth.json "$PAIRS" "$ALTERED_JSON" /tmp/findings.json /tmp/crops
```

The script checks member text, positions and edits, lists unused numeric marks inside estimated bounds and checks for a nearby negative currency prefix in intact text order. The flags guide inspection. Wider signs, invisible glyphs, reordered text and other currencies can escape these checks. The visual judgments are retrospective and incomplete. Keep the locked results and these corrections separate. The missed signs disqualify automatic use.
