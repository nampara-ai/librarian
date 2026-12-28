# Shared cash totals, missing accounts and repeated periods

The [manifest](inputs.json) registers five statements from three issuer families. It fixes public source URLs and SHA-256 hashes, page numbers, entity captions, scales, periods, column boundaries, line joins, five paired lookup targets and both private answer fingerprints. The answer preparer worked from original PDF content without reader predictions.

| Slice | Reporting entity | PDF pages | Rows | Signed amounts | Negatives | Dashes |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| j0 | Dow Inc. and Subsidiaries | 75 | 51 | 136 | 72 | 17 |
| j1 | The Dow Chemical Company and Subsidiaries | 80 | 48 | 128 | 69 | 16 |
| k0 | Urban Edge Properties | 54 | 34 | 100 | 49 | 2 |
| k1 | Urban Edge Properties LP | 59 | 33 | 97 | 46 | 2 |
| m0 | Valley National Bancorp | 96 and 97 | 55 | 154 | 63 | 11 |
| Total | Three original reports | Six pages | 221 | 615 | 299 | 48 |

Each annual grid gives 2025 through 2023, descending. Dow reports in millions. The other two families use thousands. Both Valley pages print the heading. Each single-page slice retains its original page. The two extracted pages from each multi-entity report remain separate inputs. The original reports contain intermediate pages. The second Valley page immediately follows the first in the publisher report.

## Selection and limits

These three annual reports were downloaded for the [earlier dot screen](../instance_dots9/acquisition.json), entries 33, 39 and 15. All three had empty dot candidate lists. This study used the archived source files. Selection searched publisher reports for multiple cash-flow headings near the start of pages with years and operating detail, then inspected related scope, shared totals, and true continuation cases. The choice is purposive. Report family, typography, amounts and account labels can be strongly correlated within and across documents. The five statements supply three family-level observations.

The [comparison](overlap.json) used cached prior signatures supplemented with subsequent panels. The sample had zero exact file, normalized token or grayscale thumbnail matches against 200 DP files, 1,010 ParseBench files and 260 previous finance files. The 21 earlier input manifests contained none of the three publisher IDs, URLs or original file hashes. Searches of earlier protocols and issuer names included Dow Chemical, Dow Inc., DowDuPont, Urban Edge, Vornado, Valley National and VLY. No previous graded example was identified. This screen has limited sensitivity to historical corporate relationships, shared templates and near duplicates. The acquisition records show that the raw files had previously been available. Treat the study as a new keyed sample from screened material.

## Source checks

[Preparation](prepare.py) uses the [earlier source transcription](../instance_parallel/prepare.py). It compares the original with each slice, requires pixel equivalence and matches both the text and positions of amounts using PyMuPDF and Poppler. All row and label keys remain private. [Verification](verify.py) checks the entire issuer line, scale, ordered heading, physical label ownership and amounts. The [counts](verification.json) include section sums, period carries, discontinued operations, FX effects and restricted cash. Dashes stay unvalued. The two transcriptions share a native PDF text layer.

The Dow entities have the same net movement, opening cash, closing cash and investing subtotal in all three years. Operating and financing totals differ for each year. All six net movement identities require the separately printed exchange rate effect. Dow Inc. also discloses discontinued operations separately. Both Urban Edge entities have identical operating, investing and financing summaries, changes, openings and closings. The LP's single distribution to partners equals the sum of the two distributions to shareholders and redeemable noncontrolling interests in each year. Thus five targeted labels each occur on one entity's page and are absent on its counterpart. These absences describe what each statement prints. They carry no inferred economic value.

## Grading

Keep the first decision separate from revised runs. The [lookup probe](lookup.py) calls the supplied research lookup on existing slice indices. It checks index bindings to the raw layout and source hashes. For each registered account it chooses an address by exact normalized label and source rectangle before consulting the amounts. Explicit refusal, unavailable address, mismatched owner and unsupported amounts are recorded separately. Credit requires the corresponding period, column, evidence inside the amount rectangle, a matching signed numeric transcription and an unheld response. The stricter scope count also requires the complete issuer in a title segment, supporting context text, and the expected scale in both the unit and its context. Omitted metadata can lower this count. A scope miss needs review to distinguish unavailable metadata from a wrong claim. The base statement scorer remains necessary for detecting extra rows outside the keyed queries.

The unqualified probes use the five labels in manifest order. Each query runs separately against both single-page indices. A positive lookup needs the printed label, correct physical row and all three signed values. An absent-side release is an error. Any refusal on the absent side counts as withholding. The probe cannot distinguish a genuine absence from unrelated refusal in those cases. Full-file unqualified lookup semantics and inference of the intended entity from user language require separate evaluation.

## Reproduction

Use Python 3.12, PyMuPDF 1.26.6, blake3, Poppler and curl. Set WORK to a private, previously unused directory outside the repository. The preparation script downloads missing source files or reads the pinned publisher files at WORK/raw with IDs such as j0.pdf. Preparing a second directory using cached originals reproduced all keys and slices byte for byte. For lookup, supply the corresponding native layouts and checked indices, one name.layout.json and name.json per slice. Record the candidate revision and the diagnostic separately. The optional final command recomputes prior signatures from the directories in the [preceding protocol](../instance_headlast9/PROTOCOL.md) and adds HEADLAST9.

```sh
set -eu
umask 077
F=tools/bench/instance_receipts10
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK" | cmp - "$F/verification.json"
python -B "$F/lookup.py" --root "$WORK" --layouts "$LAYOUTS" --indices "$INDICES"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE" \
  "$LOCKED" "$PAGES" "$PARALLEL" "$FINALPAGES" "$FRESH" "$REPLICATION" \
  "$FINALFRESH" "$LEADERS" "$HEADER9" "$DOTS9" "$DOTREP9" "$HEADREP9" \
  "$HEADLAST9" | cmp - "$F/overlap.json"
```
