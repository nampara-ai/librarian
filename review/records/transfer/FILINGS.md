# Signed fields in financial statements

We retained the [original plan](PLAN.md), [selector and protocol](METHOD.md), [first readings](data/first-readings.json) and [combined confirmation](data/confirmation.json). The base is the reader at `8c83614` included in `4c75772`. This report describes development through freeze E. See [validation](VALIDATION.md) for the final build.

## First use of each group

Every candidate was frozen before its group was scored. The independent observations in this table concern successive readers. An isolated executable projected the same digest-checked layouts. We kept the original executable hashes. The integrated release replay of E matched the isolated totals in each of the six groups. TableXtract ran locally at [8e5d296](https://github.com/context-dot-dev/tablextract/tree/8e5d29663fef26ef8d7f3cb032656dd9105bdc09), with its own pinned model and the same supplied HTML table regions.

| First use | Year ending | Required | Base | First reading | TableXtract | Unique key, different amount on first use |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fir A | 2024 | 5,394 | 4,004 | 4,636 | 4,559 | 0 |
| Larch B | 2024 | 3,042 | 2,689 | 2,692 | 2,968 | 0 |
| Spruce C | 2024 | 2,319 | 2,041 | 2,144 | 2,244 | 0 |
| Thousand C | 2024 | 7,154 | 6,501 | 6,977 | 6,652 | 0 |
| Retro D | 2023 | 12,656 | 10,322 | 10,804 | 12,016 | 2 |
| Archive E | 2022 | 10,413 | 7,249 | 9,998 | 8,571 | 0 |

A and B tested stacked periods, captions and sign hazards. Larch gained three logical fields. Its explicit strict decimal recovery changed from 1,303 to 2,713, a useful example of how the shared text-based metric and emitted numeric evidence can diverge. C recovered 9,121 of 9,473 across its two groups. The base had 8,542 and the peer had 8,896. Two issuers favored C over the peer, eight favored the peer and nine tied.

### Two silent substitutions

In the [Retro review](data/retro-error-review.json), both signed amounts remained correct at their original physical addresses. Each target had the right label, printed amount and column path. Its required parent section was missing. Another row in that column also used the label. The section title appeared twice. Inference supplied the parent for one occurrence, making an incorrect row appear uniquely eligible. A downstream lookup could confidently return the other amount.

E withholds unsupported section assignments when an unresolved sibling could make the lookup falsely unique. The reader also preserves stacked captions and their relationship to fiscal headers. The E rerun on Retro showed 11,904 matches and no differing amounts under unique matching keys. The move from two discrepancies to zero measures the removal of unsafe associations. The rerun includes changes informed by Retro. Spruce fell by 22 logical matches relative to its C reading.

### Reserved 2022 test

Archive had 16 previously unused issuers with 15 contributing eligible fields. All 16 had a Workiva marker. The [method](METHOD.md) records the failed availability check for the original 2025 year selection. We fixed the switch to 2022 across the entire list before the detailed Retro diagnosis. Archive remained closed to development through E.

Of 460 regions, the base matched every required field in 315. E did so in 421 and TableXtract in 364. E retained every base logical match and recovered 2,749 additional fields. Thirteen issuers improved and two tied. The paired issuer resampling interval for the pooled gain was +12.76 to +43.33 percentage points. The peer comparison gave a pooled +13.70 points, with five issuer wins, four ties and six losses. Its resampling interval ran from -0.69 to +32.40 points. These ranges describe this sample and its imbalance. Ten strict figure matches from the base were lost. The [error audit](data/archive-error-review.json) reports zero differing amounts under unique matching keys.

## Regression inventory at one fixed revision

[Optimized E, six groups and pooled results](data/release-e.json). The pooled counts include data that informed development. Each row describes one per-table lookup with a unique normalized label, complete column path and required section. The source text supplies the displayed value. The scorer handles repeated and missing identities separately. The common measure leaves extra predictions outside the selected keys unscored.

| Group | Base | E | TableXtract | E minus peer | E with every required field / tables |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fir | 4,004 | 5,174 | 4,559 | +615 | 230 / 248 |
| Larch | 2,689 | 2,956 | 2,968 | -12 | 122 / 130 |
| Spruce | 2,041 | 2,122 | 2,244 | -122 | 79 / 97 |
| Thousand | 6,501 | 7,011 | 6,652 | +359 | 313 / 331 |
| Retro | 10,322 | 11,904 | 12,016 | -112 | 503 / 554 |
| Archive | 7,249 | 9,998 | 8,571 | +1,427 | 421 / 460 |
| Pooled | 32,806 | 39,165 | 37,010 | +2,155 | 1,668 / 1,820 |

E recovered 2,906 fields the peer missed. The peer recovered 751 that E missed. Both missed 1,062. E led the peer on 15 issuers, tied 28 and trailed on 28. The observed mean issuer difference was +5.50 points. Relative to our base, 49 issuers improved and 22 tied. The score on repeated labels rose from 2,538 to 3,333 of 4,215. Negatives rose from 7,581 to 9,259 of 9,602. On the subset corroborated by the same filing's workbook, recovery rose from 22,948 to 27,484 of 28,107.

For the [metadata test](data/release-e-ablation.json), we removed 56,043 foreign namespace elements across the 1,820 regions, stripped attributes under a fixed policy and renamed inputs. Each tool returned identical table arrays and ordered scoring fields within that tool. This addresses direct dependence on embedded tags. Shared publishing templates and convenience sampling limit transfer.

## A downstream consumer

The physical test credited 33,211 and 39,671 correctly positioned and contextualized fields. One position can be exact even when another row shares its key. Strict emitted figures additionally require a decimal with ordered, supporting source cells under matching heading anchors. This measure went from 30,183 to 39,042, with 8,909 gains and 50 losses. Four issuers declined on this measure. All 39,776 attempted decimal readings at eligible positions matched the reference signed value. Several hundred lacked complete structural support.

The [joint audit](data/delivery-e.json) requires both the unique logical match and the strict figure at the expected address, with the first printed cell explicitly designated as the row label. It retains the original key multiplicity even if one row lacks a decimal. It is an additional post hoc check for Librarian. No peer score uses this definition.

| Evidence | Base | E |
| --- | ---: | ---: |
| Matched logical fields | 32,806 | 39,165 |
| Of these, missing strict figure support | 2,876 | 481 |
| Jointly supported | 29,930 | 38,684 |
| All required fields jointly supported | 1,218 | 1,580 |

There were 8,804 gains and 50 losses under this conjunction. Excluding rows that lack emitted figures before checking uniqueness would have credited four more fields on each reader. The diagnostic records that sensitivity as subset_only_match. A client should preserve every occurrence through disambiguation. The check uses reference labels to evaluate predictions. It cannot certify an individual transaction in production.

## Whole documents

[Full-file results](data/whole-e.json) use the complete HTML for all 90 issuers. One baseline parse produced each layout. Both readers preserved the same 13,597 table cell arrays covering 646,712 cells. Each selected excerpt was sought by its complete ordered grid within the original filing. There were 1,807 unambiguous matches, zero missing, zero order changes and 13 duplicate cases including six reference collisions. We counted all 246 uncertain fields against the total. A perfect excerpt score can still lose credit in this test.

Strict placements went from 33,049 to 39,431 of 40,978. Strict figures went from 30,045 to 38,802. This is a consistency test on selected excerpts within full documents. It leaves table discovery outside the selected reference set unmeasured. All 90 documents retained a review route. Each group also exercised rejection of truncated input and wrong layout digests. Both binaries returned failure and empty standard output on every negative check.

Use the working directory from [the method](METHOD.md). Set FULL to a private empty directory. Both readers use the same original whole-file layouts.

```sh
python3 "$BENCH/record_delivery.py" --work "$PWD" --first "$FIRST" --second "$SECOND"
for group in fir larch spruce thousand retro archive
do
  python3 "$BENCH/record_whole.py" "$FULL/$group" --group "$group" --fresh "$PWD" --parse "$APP" --pdfium "$PDFIUM"
  for reader in "$FIRST" "$SECOND"
  do
    python3 "$BENCH/record_whole.py" "$FULL/$group" --group "$group" --fresh "$PWD" --reader "$reader"
  done
done
```
