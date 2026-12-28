# Signed quantity transfer results

The frozen comparison used four paired HTML and native PDF tables. The two formats produced identical counts. Each line below describes one format. Each source row appears twice across the two representations.

| Projection | Correct | Missed | False positive | Precision | Recall | F1 |
| --- | ---:| ---:| ---:| ---:| ---:| ---:|
| Ordinary records | 370 | 264 | 64 | 85.25% | 58.36% | 69.29% |
| Observations | 412 | 222 | 0 | 100.00% | 64.98% | 78.78% |
| Combined | 634 | 0 | 64 | 90.83% | 100.00% | 95.20% |

| Source | True quantities | Ordinary matches | Observation matches | Correct additions | Combined false positives |
| --- | ---:| ---:| ---:| ---:| ---:|
| Airport coordinates | 64 | 0 | 64 | 64 | 0 |
| Vehicle data | 288 | 218 | 160 | 70 | 64 |
| Swiss districts | 282 | 152 | 188 | 130 | 0 |
| Generated register | 0 | 0 | 0 | 0 | 0 |

All 264 supplemental claims per format matched their literal heading and row key, signed numeric value and physical coordinates. The 32 negative longitudes all matched. All 64 inherited false positives came from the two coded vehicle attributes. Ordinary records treated engine and transmission categories as measured quantities. The combined report retains all primary figures by design, including those classifications. This is a specific reason to verify the field meaning before using a number in a calculation.

Each document parsed on the first attempt with one table, no parse notes, zero duplicated words and zero unassigned words. The raw text matched 1,027 of 1,028 reference cells per format. The one difference collapsed adjacent spaces in an airport name. The source row identifier for that schedule was the airport code. The locked score requires exact label and heading text and compares signed decimals numerically.

The independent combination and the product evidence program agreed on the entire multiset of additions for all eight files. The original records remained identical by JSON comparison and the input file digest stayed fixed. Per format, 148 observations agreed with existing figures, 264 became additions, and zero were held. That leaves disagreement handling untested on this sample.

The corpus represents three public data sources rendered into simple regular grids and a generated abstention test. It covers 634 distinct quantities. The two representations share the source data. The results apply to this sample and the pinned build. No scans, preexisting document layouts, complex headers or monetary arithmetic are evaluated.

## Receipts

TRANSFER_LOCK.sha256 has the preregistered script, protocol and input manifest hashes. Its own SHA-256 is f3f2ed30c6db9a522549c7e1250c9bab5f6d47adedca111c69fcef799162d4ca. The results file and the independent program audit retain per-case digests. TRANSFER_PLAN.md describes the replay commands and the source registry. No raw CSVs, rendered documents, field-level answer keys or parser output files are distributed.
