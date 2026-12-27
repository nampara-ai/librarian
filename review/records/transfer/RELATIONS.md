# Independent per-link review

This post hoc audit used seven previously scored synthetic PDF groups. The optional associations and new metadata were checked against the same saved baseline layouts. The question concerns a consumer interpreting the projected cells. The script reconstructs an ordinary association when a data or total row has a single word in the amount cell, a distinct label anchor carrying words and a final header anchor carrying words. It compares the exact page-local row label IDs and accepts heading IDs from the terminal header or all header anchors in their printed order. A missing header segment with no earlier evidence of a mismatch leaves the reading incomplete. A mismatch in a known label or known heading prefix is definitive. Original source cells are checked in full. A synthetic answer key identifies each intended span by source position, baseline and text, retaining all repeated values. Offsets and withheld targets are tracked separately. All counts concern this generator. No automatic resolution was tested.

Reader D revision 14 isolated executable SHA-256 was `131a0761ab9ab3a239e83f2dd1cd36113db8425a18fadd868f971c9d57d5578a`. The 1,564 proposed associations had zero source address mismatches and zero relation mismatches. All 1,564 matched eligible target triples. The 58 conflicts included 25 label mismatches and 33 terminal header mismatches. The independent relation categories partition the emitted links. Here same means the two associations use identical word IDs, different means the source disagrees on a known word sequence, and incomplete means the ordinary association lacks a full set of evidence.


|Group|Pages|Eligible|Band exact|Same|Different|Label conflicts|Header conflicts|Incomplete|Ordinary only exact|Neither exact|
|:--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
|dev|36|392|218|168|4|4|0|46|0|174|
|sides|16|146|123|92|0|0|0|31|0|23|
|reserved|81|806|556|355|9|9|0|192|0|250|
|opens|36|300|287|196|11|0|11|80|12|1|
|reserved + opens|117|1106|843|551|20|9|11|272|12|251|
|guard|50|460|144|92|16|6|10|36|242|74|
|shift|50|560|176|114|18|6|12|44|294|90|
|balanced|10|100|60|20|0|0|0|40|20|20|
|all replay|279|2764|1564|1037|58|25|33|469|568|632|

Among the 2,764 eligible targets, 1,605 ordinary associations were exact and 1,003 were missing. The remaining 156 had incorrect labels or headings. Of those 156, the alternate reading gave an exact conflicting link for 58. It was absent for 98. The ordinary projection alone supported 568 exact links. The band alone supported 527. This complementarity does not establish a selection policy.


|Group|Ordinary exact|Ordinary wrong|Ordinary absent|Wrong with band evidence|Wrong without band|Band only exact|
|:--|--:|--:|--:|--:|--:|--:|
|dev|168|4|220|4|0|50|
|sides|92|13|41|0|13|31|
|reserved|355|10|441|9|1|201|
|opens|208|11|81|11|0|91|
|reserved + opens|563|21|522|20|1|292|
|guard|334|54|72|16|38|52|
|shift|408|64|88|18|46|62|
|balanced|40|0|60|0|0|40|
|all replay|1605|156|1003|58|98|527|

The withholding controls test whether the optional evidence can safely assert a link. An ordinary association here means a complete candidate relation inferred from source cells. A complete ordinary association can exist on a page where the protocol requires abstention. Those cases are reported separately. Every proposed amount on such controls remained unlinked in the band. Explicit unresolved entries and silence have different operational implications.


|Group|Held|Explicitly unresolved|Silent|Ordinary held links|Of those, explicit|Of those, silent|
|:--|--:|--:|--:|--:|--:|--:|
|dev|60|4|56|0|0|0|
|sides|54|4|50|4|4|0|
|reserved|125|13|112|4|4|0|
|opens|112|9|103|20|9|11|
|reserved + opens|237|22|215|24|13|11|
|guard|60|24|36|26|12|14|
|shift|60|24|36|26|12|14|
|balanced|20|12|8|8|4|4|
|all replay|491|90|401|88|45|43|

## Public control

The first version compared terminal header words alone. All 34 printed amount proposals on three NIOS pages then appeared to conflict. The ordinary record actually retains Dr. and Cr. on the preceding line of the header path, while the terminal cell contains the balance label and unit. Joining the existing ordered source coordinates in the audit accounted for all 34. We updated the relation rule to accept the exact ordered path and reran the six public and 279 synthetic pages. All 34 public associations now agree via the complete path. Every synthetic summary remained identical to the earlier run. This was a change to the interpretation of agreement. The 34 amounts were already associated by the same physical observations.

A separate script uses PyMuPDF 1.26.6 on the known, visually selected NIOS detail areas. It groups native text printed at the same height, locates amounts in debit or credit, and checks both expected counts and balanced totals before comparing to the proposed label, side and amount. Pages 8, 16, 18 and 20 produced 10/10, 8/8, 0/17 and 16/16 exact, respectively, with zero additional proposals. Visual inspection identified the six unassigned totals and two unpaired labels. The script reports aggregate unresolved amounts and unpaired labels. The SSS controls have no optional links. They are unscored in this script. These development pages measure printed placement in the selected areas. Accounting intent and independent held-out accuracy remain open.

## Repeat

Use the seven processed group folders documented in [the geometry experiment](BAND_TRANSFER.md) as INPUT. The public subdirectory uses the pinned six one-page PDFs and baseline layouts under public/pdfs and public/layouts. Set PYTHONPATH to include the directory containing record_band_transfer.py. Run the metadata audit from scratch.

```sh
PYTHONPATH="$REPO/tools/bench:$PYTHONPATH" python3 "$REPO/tools/bench"/record_band_relations.py "$INPUT" "$APP_D" > relations-D14.json
PYTHONPATH="$REPO/tools/bench:$PYTHONPATH" python3 "$REPO/tools/bench"/record_band_placement.py "$INPUT/public" "$APP_D" > placement-D14.json
PYTHONPATH="$REPO/tools/bench:$PYTHONPATH" python3 "$REPO/tools/bench"/record_band_relations.py "$INPUT" "$APP_C" --derive > relations-C.json
```

Use --derive for an earlier build that lacks the new fields. That run derives the categories and skips the metadata acceptance check. The D audit expects those fields and returns an error after writing aggregate diagnostics if any metadata differs. The number of emitted links has a separate source-based check. The test establishes consistency and conditional correctness on these generated examples. Many templates share rows and fonts.


## Integrated replay

The D release executable (SHA-256 `364e1e4e2e849347865d66586555c3ecb92a7d5af68602f252685e4cea75e5ea`) and the later isolated E reader (SHA-256 `c3fdcdbdd09ead4956eecb90fc7e994814d9590acb20de67905414b21034c16d`) reproduced both D14 JSON files exactly. Running the C release executable (SHA-256 `1cc66f7458d64e9c248930ec6ca162318f58fa3f4381fbfe06acb2299096eb64`) with --derive produced the same derived counts. That earlier output did not include per-link metadata.

Across the 285 earlier layouts the D14 and E readers had identical band output and original cell contents. Comparing entire reports showed two tables with changes in section ancestry and review state, affecting four development and six former reserved row contexts. E includes additional changes outside the geometry optimization. An isolated test of the page ordering optimization alone returned identical entire reports on all 285 layouts. See [the cost check](SPEED.md).
