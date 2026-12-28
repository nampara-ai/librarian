# Checking touching digits on scanned tables

An ordinary review can read the same wrong number twice. On the [1935 birth statistics pages](BRUNEL_GROUPS.md) both OCR views read three printed eights as sixes. The existing page check missed all three. A cut at the other end of an amount could prevent comparison of every digit.

The optional `--touching` check flagged all three. It retained every original proposal, including one that would replace a correct original. Treat a disagreement as a request to inspect the image. Agreement and silence leave the original uncertainty in place.

## Method

1. Use the ordinary ruled review and its warnings. Form the existing page bank from original single words with confidence at least 0.85, matching cuts, character counts and heights. Skip warned cells. Use up to 128 examples per digit after excluding the target row and any overlapping row. The bank expires with the page.
2. Find uninterrupted runs of dark columns in the ink box. For a run wider than its height and at least nine pixels tall, take the median width of reference digits within 20 percent of its height. Require at least eight digit classes. Accept a width within one third of a pitch of two, three or four pitches. Divide the run into that many equal windows with rounded edges. Tighten each vertically. Placement uses pixels and reference widths. The proposed string has no role in placement or training.
3. Require at least one split, a matching overall count, at most 16 positions, the expected height separation for digits and marks, and a plain unsigned numeric proposal. Excessive spacing, a warning or a missing calibration stops the check. Punctuation occupies a position and receives no digit vote.
4. Compare each digit separately with the [existing 16 by 16 matcher](BRUNEL_DIGITS.md). A vote requires support from two distinct nonoverlapping rows and separation from the closest competitor. For a conflict, also require a size-compatible example of the proposed digit from another row. A failed position can abstain independently.

`touch_checks` contains the original cell index, the occupied spans, any inferred pitch, a nullable vote per position and the conflicting positions. The example pairs address a cell and a zero-based character of its sole original word. Each conflict includes a proposed-digit example for inspection. `prior_count_matches` says whether the previous cuts gave the same count. It says nothing about their labels. No alternate amount is emitted.

## Trials

The first 12 pages are the call reports, annual reports, Canadian tables and birth statistics from the grouped-amount study. I used them to investigate failure and set the rule. An initial version required the two opposing witnesses. I added the proposed-digit example requirement and replayed the checks. The two versions gave the same set of flags on the first 24 pages.

New scans were selected and keyed independently from public scans. The research used the original page orientation and single-page grayscale PNGs. The numbers below are one-based PDF pages. Field counts include blanks, printed dashes and uncertain readings. The keys, PNGs, layouts and review files stay private. SHA-256 checks excluded identical PNGs from 139 earlier pages and within this trial. Different renderings of a common original could evade that check. The different volumes matter.

- The first nine pages cover [1923 mortality](https://www.cdc.gov/nchs/data/vsushistorical/mortstatsh_1923.pdf) 78, 135, 420 at 180 dpi, the [1933 Comptroller report](https://fraser.stlouisfed.org/files/docs/publications/comp/1930s/compcurr_1933.pdf) 157, 184, 520 at 200 dpi and [Massachusetts agriculture](https://www2.census.gov/library/publications/decennial/1920/bulletins/agriculture/agriculture-ma.pdf) 12, 14, 17 at 220 dpi. These contain 919 amounts, 73 blanks and 13 uncertain readings.
- The next stress test used [1946 vital statistics](https://ftp.cdc.gov/pub/Health_statistics/NCHS/Publications/DVD/DVD_1/VSUS_1890-1974/1890-1974/1946_VSUS_1.pdf) 105, 110, 142 at 190 dpi. It includes 309 amounts, 71 printed dashes and 10 uncertain readings.
- The seven pages reserved for the [feature comparison](BRUNEL_FEATURES.md) cover [1940 vital statistics](https://www.cdc.gov/nchs/data/vsus/VSUS_1940_1.pdf) 215, 303, 401, 502 at 210 dpi and Comptroller reports for [1920](https://fraser.stlouisfed.org/files/docs/publications/comp/1920s/compcurr_1920_Vol2.pdf) 605, 179 and [1940](https://fraser.stlouisfed.org/files/docs/publications/comp/1940s/1940/compcurr_1940.pdf) 227 at 180 dpi. They contain 890 amounts, 180 dashes, 22 blanks and six uncertain readings.

| Sample | Original proposals on full pages | Checks | Checks with any vote | Prior count failed | Flags | Confirmed errors | False alarms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Earlier 12 | 609 | 180 | 169 | 37 | 7 | 6 | 1 |
| First nine | 387 | 108 | 102 | 2 | 2 | 1 | 1 |
| 1946 | 87 | 49 | 40 | 19 | 7 | 2 | 5 |
| Reserved seven | 447 | 46 | 39 | 3 | 1 | 0 | 1 |

Two independent visual readers transcribed shuffled crops without OCR answers. They checked every flag. Of the seven earlier flags, five involved a failed prior count. Four of those five challenged real errors. One challenged a correct eight. The two other flags overlapped the earlier conflict test. That test had flagged seven amounts, four of them wrong. Each method misses errors the other sees.

The fixed keys cover a subset of the full pages. On the 35 original 1935 proposals, 22 received checks. All three errors triggered conflicts in the touching runs. None of the 32 correct proposals drew a flag. On the first nine new pages, the grid located 612 of 992 keyed fields and the default review suggested 125 correct amounts. Both flags fell outside the keys. On the 1946 pages the grid located 361 of 380 fields. The check caught one of three wrong proposals among 26 keyed suggestions and challenged one correct amount. On the reserved seven it located 269 of 1,092 fields, missed all four key disagreements among 77 suggestions and flagged one correct amount. One of the four references is disputed. The key remains fixed.

## Comparing segmentation on the same ink

`--window-study` records both sets of votes before consulting a proposal. It includes source boxes and up to 1,024 eligible pairs per page in reading order, with a skip count. `cuts: null` means segmentation failed. An individual null element indicates abstention. The study can cover cells without proposals. It keeps existing warnings. Its raw votes have no authority to fill a cell.

The scorer supplements a missing cut vote when the two arrays have equal length and all shared votes agree. It uses the window array alone if segmentation failed. It counts individual votes against equal-length references and reports votes at other lengths separately. A full wrong string counts even at the wrong length. The supplemental rule was examined on earlier scans. These are diagnostic replays.

| Sample | Keyed pairs | Correct / wrong digits with cuts | Correct / wrong digits with windows | Extra correct / wrong digits after combining | Extra votes at unmatched lengths | Extra exact / wrong full strings |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1935 | 115 | 242 / 0 | 353 / 2 | 127 / 1 | 0 | 20 / 0 |
| First nine | 202 | 356 / 3 | 357 / 1 | 33 / 0 | 13 | 10 / 0 |
| 1946 | 125 | 121 / 2 | 170 / 3 | 69 / 1 | 10 | 5 / 1 |
| Reserved seven | 87 | 195 / 0 | 235 / 1 | 53 / 1 | 9 | 3 / 0 |

Combining the two readings on the 19 new pages completed 18 additional exact strings and one additional wrong string. A complete optical string still needs verification of boundaries, signs, marks, ownership and the original OCR evidence. All existing holds and proposals stay intact.

## Cost and checks

Across 31 pages, each mode retained 4,854 crop attempts and 82 OCR sheet calls. Removing the additional field left the same parsed JSON as the previous default in every case. The window study emitted 3,619 pairs with zero skipped. I used a separate build of the review modules for the bulk comparison and matched the Cargo example against ten study pages across all ten groups, four touching cases and the default, grouped and local-threshold modes.

The incremental Rust check took 0.28 ms at the median page and 13.39 ms on the slowest page. These are medians of five calls per page in an optimized local harness using decoded pixels and existing cells. They exclude decoding, OCR, serialization and the larger window study. Machine load varied.

## Reproduction

Use the same upright image, layout and language in each arm. Repeat the page commands for each image. Choose one optional mode per invocation. The layout digest must match the image. The private key follows [the ruled review format](../tools/bench/ruled_review.py).

```sh
cargo build --release --locked -p librarian-native --example ruled_review
reader=target/release/examples/ruled_review
mkdir -p layouts control touching study
librarian parse images/page.png --ocr --words --pdfium "$PDFIUM" -o layouts
"$reader" images/page.png layouts/page.layout.json eng > control/page.json
"$reader" images/page.png layouts/page.layout.json eng --touching > touching/page.json
"$reader" images/page.png layouts/page.layout.json eng --window-study > study/page.json
python3 tools/bench/ruled_touching.py private-key.json images layouts control touching
python3 tools/bench/ruled_windows.py private-key.json images layouts control study
```

The Python checks use Pillow and blake3. They compare the original JSON, reconstruct the occupied runs, verify source references and row exclusions, and measure votes against the key. The window audit recomputes the pitch from the supplied sources. Neither scorer reimplements native visual matching. Use the study for analysis and the smaller check for inspecting a proposal.
