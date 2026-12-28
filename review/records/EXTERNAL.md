# External record checks

At the final freeze, on five fresh issuers with 147 supplied HTML table regions, Librarian linked 2,090 of 2,954 signed amounts to the exact printed row, fiscal header and source positions (70.8%). On the common logical-key comparison it recovered 2,081 (70.4%). TableXtract recovered 2,265 (76.7%). The largest remaining loss came from incomplete column headings. Preserve the original table and require review before treating a fiscal amount as authoritative.

This report separates three sequential freezes. A new group of issuers tested each change. Earlier-group reruns measure regressions. Each source table was isolated from a public annual [SEC filing](https://www.sec.gov/edgar/search/) before testing. All rates are recovery of selected fields. None measures full filing discovery, PDF reading, OCR or precision on extra predictions. See [the third sample](#third-sample-and-final-freeze) for the final held-out comparison and the effect of zero-width spaces in the reference.

## Plan locked before parser runs

Use seven public annual SEC reports and their companion workbooks. Keep whole issuers separate. Develop the measurement on Apple (Workiva). Reserve Alphabet, Amazon, Meta and Tesla for issuer transfer within the Workiva family. Hold out Microsoft (DFIN) and Nvidia separately for transfer across other source layouts. The holdouts stay sealed until candidate freeze. No test item drives a parser change. Preserve both failures and successes.

Use intact table subtrees, serialized as individual HTML documents with the original tags, style attributes, spans, monetary text and blanks. This evaluates extraction within a given table region. Full filing discovery, page OCR, scale inference and calculation of legal or financial facts fall outside this check.

Select tables from the source XML before running either parser. Require at least two distinct printed fiscal years and three eligible amounts. Restrict values to USD million entries with an inline monetary tag, identifiable period and matching visible year, one amount per source cell, a named first column and legible printed signed digits. Use the reported unit, scale and fiscal period from inline XBRL as reference metadata. Preserve the displayed accounting sign, since a cash outflow can be tagged as a positive magnitude. Exclude unsupported spans, duplicate or ambiguous period columns, and unsupported number formats. Record exclusions. Separately flag the subset with matching normalized labels, printed signed figures and fiscal dates in the SEC workbook. Both files describe the same filing.

Score every selected amount against the associated row label and complete parent-to-leaf header path. Repeated labels also require the relevant section when one exists. Score source positions, signs and year matches separately to identify the cause of a loss. A mislabeled year fails even with the correct amount and a partially matching header. A missing table, ambiguous association or missing value gets no credit. Track the number of eligible and matched facts, complete tables, covered negative amounts and duplicated labels. Count a fact as matched only once. Use unmodified parser header flags for the baseline, then the derived record view on the same layout. These are narrow recovery checks. They do not penalize unrelated additional predictions or establish general accuracy.

The frozen reference generator retained 3,657 amounts across 164 tables from the six reserved issuers. Within supported, nonnested tables it excluded 3,012 numeric tag occurrences. Those exclusions comprise 1,091 period mismatches or missing dates, 793 duplicate periods, 672 unit or scale mismatches, 271 unsupported tag counts or row labels, 135 displayed amount mismatches or unrecognized formats and 50 instances in tables with too few eligible values or periods. It skipped another 44 empty or unsupported tables. Nested parent tables are skipped before these counts. Apple contributed 24 development tables and 502 eligible amounts, outside the reserved totals.

## Reproduce

Use Python 3.12.16, lxml 6.1.1, openpyxl 3.1.5 and blake3 1.0.12. Supply the paths to the script, tested parser, candidate executable and PDFium library in `E`, `APP`, `BIN` and `PDFIUM`. Run outside the repository. The `sources` action lists the local filenames followed by the public URLs. Place the two originals per issuer at those names in the working directory. Respect SEC fair access rules. The script pins their bytes and hashes the generated inputs and answer keys. It never uploads a file.

```sh
group=dev  # also issuers and layouts
python3 "$E" sources "$group"
# Place the original files in the working directory.
python3 "$E" prepare "$group"
"$APP" --library "$PWD/private" parse "$group/input" -o "$group/raw" \
  --pdfium "$PDFIUM" --create-output --words --furniture --link-labels --jobs 1 --json \
  >"$group/parse.jsonl"
python3 "$E" score "$group" --records "$BIN"
```

The scorer requires all input and layout digests and a clean first attempt per document. An incomplete or degraded parse invalidates the run. On completed runs, a missing or split table scores zero. Every table in the denominators came from XML inspection before extraction. The holdout scorer reports aggregate counts. The script accepts `--verbose` for per-table development counts.

For each money cell the script checks the nonempty row index, its first column label, the nonempty field ordinal, and the signed displayed decimal amount. It separately checks the exact fiscal year, then the complete ordered column-heading path. A repeated row label with a preceding stand-alone section name requires that section in the final check. “All required” means all eligible amounts passed. It does not imply that every cell, footnote or additional row was correct. The companion workbook check looks for the same normalized label, fiscal end date and signed amount on a dollar-in-millions sheet within that filing. It is an additional consistency check on the reference. SEC derives both artifacts from the same issuer's submission.

The baseline constructs paths from cells marked as headers in the original layout. It has no explicit section field. The paired measurement projects the identical layout with the records command and verifies its digest. Compare `placed_signed` and `strict` separately. A change in the latter can result entirely from adding a missing label to a previously intact amount.

Normalization applies Unicode NFKC, case folding, whitespace removal and minus-sign equivalence. Accounting parentheses indicate a negative number. Exclusions include nested tables, unsupported row spans, multi-tag values, non-USD or differently scaled cells, duplicate or missing years, unsupported formats and tables lacking sufficient dated entries. These checks cover printed text in the chosen tables. They leave other units, duplicated periods, company comparisons within a single cell, hidden text, redaction and rendering differences unqualified.

## Supplementary paired check, fixed before reserved evaluation

Use the same locked sources, eligible facts and document groups for both local tools. TableXtract returns keyed records without physical row offsets. For this comparison drop the physical offset requirement for both tools. Require the entire ordered column path, row name and signed monetary amount in one record. For repeated labels with a section, use the innermost reported section and allow a trailing colon to be omitted for either tool. Map repeated TableXtract keys back to their documented column paths, including numbered suffixes. Group by exact logical field identity. A repeated key without a unique section, a missing result, a wrong number or a duplicated prediction earns zero for that key. Permit normalization of accounting signs, grouping commas, case and whitespace. Keep fiscal periods distinct. Count matched signed values, negative entries, repeated labels under sections, totals whose source label begins with Total, Subtotal or Grand Total, the workbook-corroborated subset and tables with all required entries recovered. The total check measures recovery of amounts on printed total lines. It leaves independent arithmetic validation and role classification to separate controls.

Exercise one full file per command sequence, alternating the order of tools. Use one local Librarian parse and one records process for each input. Use the pinned TableXtract source CLI in a new Node process for each input. Timing includes process startup and output serialization. Temp directories, comparison and scoring are outside the timed sections. Run without network calls. Keep outputs private. These observations include startup, differing runtime costs and different products written by each tool. They do not measure steady-state inference or throughput on a dedicated system. The original Apple diagnostic used an in-process Node API. Report any subsequent Apple CLI results as development only.

The peer script checks the TableXtract commit and model digest. Review that code before running it. Supply a local, clean checkout of [8e5d296](https://github.com/context-dot-dev/tablextract/tree/8e5d29663fef26ef8d7f3cb032656dd9105bdc09) and Node 24.24.0. This call needs no npm dependencies. Use the original files outside this repository. The script imports the adjacent primary scorer.

```sh
python3 "$(dirname "$E")/record_external_peer.py" "$group" \
    --peer "$TX" --binary "$BIN" --pdfium "$PDFIUM"
```

Both tools consume the same tables. Timing includes two Librarian processes per input (parse with Markdown, layout and receipt output, then records) and one TableXtract process (Node with TypeScript type stripping and JSON records). Both run serially. Each digest check on the scoring side falls outside the timed process. Do not sum these timings with the primary run, which reads precomputed layouts. The key comparison requires one unambiguous prediction for each unique logical field. Other fields are outside its denominator. An unmatched key can indicate abstention, an omitted record or a difference in naming or hierarchy. Different decimal values under matching unambiguous keys are counted separately. TableXtract training data overlap with the chosen filings is unknown.

## Additional record diagnostics

The primary comparison uses the visible first-column label even when a tool supplies no explicit stub. `label_strict` restricts successes to records identifying that same label column. `total_strict` counts signed values from rows beginning with Total, Subtotal or Grand Total. `total_role` additionally requires an explicit total role. These counts describe values, not the number of rows.

For the optional numeric interpretation, `figures_attempted` counts reference positions with at least one numeric proposal at the source field. `figures_decimal` requires exactly one proposal and an equal signed decimal. `figures_strict` additionally requires successful primary matching, a list of existing source parts in ascending order including the digit-bearing column, a common leaf anchor across all of their spans and the same amount parsed independently from those parts. Missing figures have no credit in the full-coverage measure. Checks over ineligible rows and unrelated extra predictions do not contribute.

`checks` counts complete groups assessed arithmetically. `residuals` counts groups with a nonzero residual in any column. `swap_hints` counts proposed exchanges for human inspection. A nonzero residual can arise from rounding, omitted subgroups, different accounting conventions or an extraction error. There is no independent formula reference here.

## Scoring sensitivity, development

A controlled check modified a copy of the projected cells or column labels of Apple's 45 eligible operating-statement values. Both scoring functions returned 45 matches before each change. Swapping two adjacent period amounts in the first value row gave 43. Replacing one fiscal year across its column gave 30. Removing the shared parent header gave zero. Reversing one sign gave 44. Removing the row's section link gave 42. These independently applied mutations exercise scoring; they did not alter the parser, the input tables or the locked labels.

The peer scorer first imports the same TableXtract HTML API once for all files in each cohort. The scorer requires identical decoded JSON from the single-process API and every individual CLI call. `batch_wall` includes Node startup, reading, extraction, model load and serialization. `batch_inner` includes file reads and extraction after import, before JSON output. Individual CLI timing includes repeated loading. There is no matching in-process throughput measurement for Librarian.

## Frozen run, 2026-12-27

Librarian at `c4bbe80` used the same local debug executable for HTML parsing and record projection. Its SHA-256 was `25cc1d6d8d64d5c17ac028ceda94346ce4ae31e3caf7842ad87ab7f61ba1a7e8`. Each file contained a single source table. The scripted checks verified input and result digests. Results below are micro-averages over eligible values, with development separated. The last column pools both reserved groups.

| Source position and header check | Apple, development | New issuers | Other layouts | Reserved |
| --- | ---: | ---: | ---: | ---: |
| Original layout, placed signed figures | 502/502 (100.0%) | 2,327/2,327 (100.0%) | 1,330/1,330 (100.0%) | 3,657/3,657 (100.0%) |
| Explicit headers, strict | 0/502 (0.0%) | 0/2,327 (0.0%) | 0/1,330 (0.0%) | 0/3,657 (0.0%) |
| Records, placed signed figures | 502/502 (100.0%) | 2,327/2,327 (100.0%) | 1,330/1,330 (100.0%) | 3,657/3,657 (100.0%) |
| Correct fiscal year | 502/502 (100.0%) | 2,302/2,327 (98.9%) | 663/1,330 (49.8%) | 2,965/3,657 (81.1%) |
| Full ordered header | 502/502 (100.0%) | 2,296/2,327 (98.7%) | 325/1,330 (24.4%) | 2,621/3,657 (71.7%) |
| Strict including repeated section | 502/502 (100.0%) | 2,266/2,327 (97.4%) | 325/1,330 (24.4%) | 2,591/3,657 (70.9%) |
| All eligible amounts in table | 24/24 (100.0%) | 94/100 (94.0%) | 11/64 (17.2%) | 105/164 (64.0%) |
| Workbook subset | 381/381 (100.0%) | 1,756/1,784 (98.4%) | 232/924 (25.1%) | 1,988/2,708 (73.4%) |
| Negative values | 127/127 (100.0%) | 485/487 (99.6%) | 80/336 (23.8%) | 565/823 (68.7%) |
| Repeated names under sections | 128/128 (100.0%) | 219/249 (88.0%) | 19/149 (12.8%) | 238/398 (59.8%) |
| Printed total values | 81/81 (100.0%) | 269/274 (98.2%) | 32/133 (24.1%) | 301/407 (74.0%) |
| Total value and total role | 81/81 (100.0%) | 269/274 (98.2%) | 32/133 (24.1%) | 301/407 (74.0%) |
| Strict with explicit label column | 502/502 (100.0%) | 2,266/2,327 (97.4%) | 325/1,330 (24.4%) | 2,591/3,657 (70.9%) |
| Numeric interpretation attempted | 502/502 (100.0%) | 2,278/2,327 (97.9%) | 591/1,330 (44.4%) | 2,869/3,657 (78.5%) |
| Correct decimal among attempts | 502/502 (100.0%) | 2,278/2,278 (100.0%) | 591/591 (100.0%) | 2,869/2,869 (100.0%) |
| Strict numeric figure with source parts | 502/502 (100.0%) | 2,248/2,327 (96.6%) | 279/1,330 (21.0%) | 2,527/3,657 (69.1%) |
| Arithmetic checks | 21 | 78 | 9 | 87 |
| Checks with residual | 0 | 17 | 2 | 19 |
| Checks with possible swap | 0 | 0 | 0 | 0 |
| Tables flagged total unchecked | 7 | 27 | 33 | 60 |

The 1,066 strict misses break down by the first failed condition. Fiscal-year recognition failed on 692, another 344 lacked a matching full header path, and 30 lacked the required section. The original layouts retained all eligible signed amounts and row positions. Using their explicit header flags produced zero complete associations. The record view recovered 2,591 associations. Its 97.4% recovery on the four new same-family issuers and 24.4% on the two other issuers show substantial transfer risk. A displayed number can be correct and still carry an incorrect or missing heading. Require reviewer confirmation of fiscal context. Results here cover six issuers in selected table fragments, with many values per company. They carry no estimate of error rates on arbitrary legal documents.

### Same logical fields across tools

| Logical field check | Apple, development | New issuers | Other layouts | Reserved |
| --- | ---: | ---: | ---: | ---: |
| Signed value, Librarian | 502/502 (100.0%) | 2,248/2,327 (96.6%) | 319/1,330 (24.0%) | 2,567/3,657 (70.2%) |
| Signed value, TableXtract | 502/502 (100.0%) | 2,309/2,327 (99.2%) | 1,037/1,330 (78.0%) | 3,346/3,657 (91.5%) |
| All eligible in table, Librarian | 24/24 (100.0%) | 93/100 (93.0%) | 10/64 (15.6%) | 103/164 (62.8%) |
| All eligible in table, TableXtract | 24/24 (100.0%) | 98/100 (98.0%) | 41/64 (64.1%) | 139/164 (84.8%) |
| Workbook subset, Librarian | 381/381 (100.0%) | 1,750/1,784 (98.1%) | 226/924 (24.5%) | 1,976/2,708 (73.0%) |
| Workbook subset, TableXtract | 381/381 (100.0%) | 1,775/1,784 (99.5%) | 714/924 (77.3%) | 2,489/2,708 (91.9%) |
| Negative values, Librarian | 127/127 (100.0%) | 485/487 (99.6%) | 76/336 (22.6%) | 561/823 (68.2%) |
| Negative values, TableXtract | 127/127 (100.0%) | 486/487 (99.8%) | 256/336 (76.2%) | 742/823 (90.2%) |
| Repeated names, Librarian | 128/128 (100.0%) | 219/249 (88.0%) | 13/149 (8.7%) | 232/398 (58.3%) |
| Repeated names, TableXtract | 128/128 (100.0%) | 243/249 (97.6%) | 111/149 (74.5%) | 354/398 (88.9%) |
| Printed totals, Librarian | 81/81 (100.0%) | 266/274 (97.1%) | 32/133 (24.1%) | 298/407 (73.2%) |
| Printed totals, TableXtract | 81/81 (100.0%) | 274/274 (100.0%) | 111/133 (83.5%) | 385/407 (94.6%) |
| Ambiguous key, Librarian | 0 | 24 | 6 | 30 |
| Ambiguous key, TableXtract | 0 | 18 | 6 | 24 |
| Different number under unique key, Librarian | 0 | 0 | 0 | 0 |
| Different number under unique key, TableXtract | 0 | 0 | 0 | 0 |

Of 3,657 reserved amounts, both tools matched 2,564. Librarian alone matched 3. TableXtract alone matched 782. Neither recovered 308.

On 164 reserved files in this shared environment the separate Librarian CLI calls took 39.32 seconds in total (29.55 parse and 9.77 records). Separate TableXtract CLI calls took 187.20 seconds. TableXtract's two single-process batches took 6.08 seconds including Node startup, with 3.87 seconds inside the extraction loop. The CLI and batch outputs agreed for every input. The application startup costs and outputs differ. A matched in-process speed comparison remains open.

## Additional issuers, second freeze

After the first aggregate revealed problems on other layouts, designate Oracle FY2024 as development material. For a fresh test, reserve FY2024 filings from Donnelley Financial Solutions, Devon Energy, ManpowerGroup and NOV. Each uses the DFIN New ActiveDisclosure generator. This targets transfer between issuers within one family. Keep the earlier scores intact.

Lock the full sample before inspecting any prediction. The combined input and truth SHA-256 is `98cfc36934563c11a6ed29e8bfd1ec2ff9d79df0d455417324b71d5e0f7749db`. There are 112 tables, 2,302 eligible amounts and 1,840 workbook matches. The frozen selector excludes 701 duplicate periods, 57 values in tables with insufficient periods or values, 371 tag-count or row-label cases, 805 unit or scale mismatches, 156 number format or amount mismatches and 1,701 period mismatches. It skips one unsupported or empty table. Oracle contributes 683 eligible amounts across 23 development tables.

Use `tools/bench/record_external_transfer.py` as `E` and `group=transfer` in the commands above, or `group=orcl` for development. This wrapper adds inputs and digests. It calls the unmodified primary scorer and invokes the original peer scorer under `python3 "$E" peer "$group" --peer "$TX" --binary "$BIN" --pdfium "$PDFIUM"`. Run the primary scorer twice over the same original layouts with the two records executables. Keep release decisions separate from this diagnostic.

### Additional sample results

The initial binary generated both sets of layouts. The second projection used an isolated build of the same records code and formatter, SHA-256 `74c251c010f546042eecf26ec74b0d24c1f427c00c33bcf247265753f43d72d4`. The full debug CLI at `36edca4` (SHA-256 `125fd891eca3de26c035c8bb99822fef9927e025067a332049aec278e406bc49`) returned identical decoded JSON on all 23 Oracle development tables. The logical-key comparison used the original peer matching code and a single local TableXtract batch on the same HTML. Both Librarian readers used the same receipt-checked layouts. The peer comparison drops the physical ordinal, so repeated or ambiguous keys can change the result.

| DFIN, 112 reserved tables | Initial | Second | TableXtract |
| --- | ---: | ---: | ---: |
| Correctly placed and signed | 2,302 | 2,302 | n/a |
| Correct fiscal year | 2,271 | 2,271 | n/a |
| Full header | 2,180 | 2,183 | n/a |
| Strict, including positions | 2,063/2,302 | 2,066/2,302 | n/a |
| Tables with all required positions | 92 | 93 | n/a |
| Workbook strict | 1,717/1,840 | 1,717/1,840 | n/a |
| Correct signed decimal among attempts | 839/839 | 1,188/1,188 | n/a |
| Strict figure with source parts | 746 | 1,085 | n/a |
| Arithmetic checks with residual | 3/23 | 5/32 | n/a |
| Swap hints | 0 | 0 | n/a |
| Tables with unchecked totals | 47 | 42 | n/a |
| Logical field recovery | 2,037/2,302 | 2,040/2,302 | 2,162/2,302 |
| All logical keys in table | 90 | 91 | 101 |
| Logical, workbook subset | 1,709/1,840 | 1,709/1,840 | 1,727/1,840 |
| Logical, repeated sections | 106/237 | 106/237 | 196/237 |
| Logical, negative | 544/572 | 544/572 | 551/572 |
| Logical, totals | 206/250 | 206/250 | 234/250 |
| Ambiguous keys | 52 | 52 | 56 |
| Different amount under matching unique key | 0 | 0 | 0 |

The second reader gained three strict and three logical matches. It retained every previous match. The 236 remaining strict misses comprise 31 fiscal-year misses, 88 further path failures and 117 section failures. Strict numeric figures with supporting parts gained 339. Their coverage reached 47.1% of eligible amounts. TableXtract recovered every logical match of the second reader and 122 additional keys. Repeated sections account for 90 of its additional matches. Both missed 140. The Oracle development sample moved from 577 to 681 strict matches out of 683.

On the original 164 reserved tables, the second reader reached 2,597 strict and 2,573 logical matches, gaining six in each and losing zero. The original other-layout group remained at 325 strict and 319 logical out of 1,330. Strict figures with parts rose to 2,551 overall. Apple development retained all 502 matches. Treat these reruns as regression checks because the initial aggregate had already guided the choice of a new development set.

Use the cached comparison for overlap counts. Supply absolute paths to the original and second readers. The scorer requires a clean original receipt and verifies every layout digest. Add `--verify-second /path/to/full/cli` for an exact decoded output comparison against the second reader.

```sh
python3 "$(dirname "$E")/record_external_cached.py" "$group" \
    --peer "$TX" --first "$OLD" --second "$NEW"
```

## Third sample and final freeze

After diagnosing section and header transfer risk, select a third development filing. Waste Management FY2024 used the Toppan Merrill Bridge iXBRL generator. Reserve four new FY2024 issuers using that generator (O-I Glass, Amphenol, Watts Water Technologies and Ball), plus a separate FY2024 Teva filing. All are distinct from the earlier cohorts. Pin each original pair of files and each input and reference digest. Run both scorers below on identical HTML and identical source layouts.

### Invisible placeholders

The first reference generator, v1, counted zero-width space U+200B as printed content. Development inspection showed these characters filling blank rows, cells and header positions. They shifted the expected row and field ordinals and introduced invisible header elements. Both tools returned zero logical matches on that development set. Before any reserved prediction on the new sample, freeze v2 with a single normalization change. Remove U+200B on both sides of the comparison and regenerate reference keys, using the existing nonempty-row and field rules. Keep v1 as a sensitivity control. Preserve v1 for every earlier cohort. Only the scoring scripts perform this change.

The selected XML subtrees contained 1,096 such spacer cells in Waste Management and 9,112 in the four reserved Bridge issuers. Every v1 key in those sets contained U+200B. The corresponding count was zero in all 323 earlier selected tables (including development) and in all 37 Teva tables. These are aggregate counts of decoded text.

The second reader below is the fiscal change at `36edca4`. The final reader is the footnote change at `8c83614`, measured with the isolated records build `0f03ff899e099d1d9c92e2fab6342b0253b35b70df096efc297cfeb1738ba3fa`. The full debug CLI (SHA-256 `35d4e5522e7b76942558a503a2af3ba12d0b87869a185798312ed073288690aa`) returned identical decoded JSON to the isolated final reader on all 24 Waste Management development tables. Both readers used the original parser's receipt-checked layouts. The comparison holds every HTML input byte constant across v1 and v2. The different counts come from regenerating the eligibility checks and visible positions.

| Cohort and scoring | Eligible | Strict, second | Strict, final | Logical, second | Logical, final | Logical, TableXtract |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Waste Management development, v1 | 505 | 0 | 0 | 0 | 0 | 0 |
| Waste Management development, v2 | 483 | 461 | 483 | 453 | 475 | 475 |
| Four Bridge issuers, v1 | 2,350 | 0 | 0 | 0 | 0 | 0 |
| Four Bridge issuers, v2 | 2,257 | 1,827 | 1,834 | 1,818 | 1,825 | 1,981 |
| Teva, both versions | 697 | 256 | 256 | 256 | 256 | 284 |
| Five reserved issuers, v1 | 3,047 | 256 | 256 | 256 | 256 | 284 |
| Five reserved issuers, v2 | 2,954 | 2,083 | 2,090 | 2,074 | 2,081 | 2,265 |

The v2 physical and logical measures each gained seven previously missed values and retained all earlier matches on the five new issuers. All seven gains came from the four Bridge issuers. The Teva result illustrates a practical problem. The final reader recovered 691 year associations there, up from 647. Complete headers remained at 258. Two further associations lacked the required section. The strict result remained at 256.

| Five reserved issuers, v2 | Second | Final | TableXtract |
| --- | ---: | ---: | ---: |
| Signed and correctly placed | 2,954 | 2,954 | n/a |
| Correct year | 2,825 | 2,876 | n/a |
| Full header | 2,122 | 2,129 | n/a |
| Strict positions, all required in table | 81/147 | 83/147 | n/a |
| Strict, workbook subset | 1,761/2,196 | 1,765/2,196 | n/a |
| Strict, negative | 645/779 | 648/779 | n/a |
| Strict, printed totals and total role | 166/250 | 166/250 | n/a |
| Strict, repeated sections | 127/311 | 127/311 | n/a |
| Exact decimal among attempts | 1,772/1,772 | 1,811/1,811 | n/a |
| Strict figure with source parts | 1,444/2,954 | 1,447/2,954 | n/a |
| Arithmetic checks with residual | 8/33 | 9/34 | n/a |
| Swap hints | 0 | 0 | n/a |
| Tables with unchecked totals | 47 | 46 | n/a |
| Logical, all required in table | 79/147 | 81/147 | 98/147 |
| Logical, workbook subset | 1,752/2,196 | 1,756/2,196 | 1,829/2,196 |
| Logical, negative | 643/779 | 646/779 | 661/779 |
| Logical, printed totals | 164/250 | 164/250 | 191/250 |
| Logical, repeated sections | 127/311 | 127/311 | 216/311 |
| Ambiguous keys | 15 | 15 | 15 |
| Different amount under matching unique key | 0 | 0 | 0 |

Of the 864 remaining strict misses on the five issuers, 78 failed the fiscal year check, 747 more failed the complete header and 39 more failed the section check. The final reader and TableXtract both recovered 2,078 logical keys. Librarian recovered three additional keys and TableXtract recovered 187 additional keys. Both missed 686. TableXtract recovered 89 more repeated-section values. Correct decimals appeared on all attempted reference positions, with strict source-anchored coverage of 49.0%. The extra residual arose on Teva. Independent review of the arithmetic and contextual labels remains important.

### Regressions on the earlier cohorts

All figures use the original v1 scorer. Retain each group's earlier results above as the external evidence at the time of its freeze. The reruns here are regression checks.

| Earlier reserved sets | First six issuers | Four DFIN issuers |
| --- | ---: | ---: |
| Eligible | 3,657 | 2,302 |
| Final strict | 2,622 | 2,098 |
| Strict gains / losses since second | 25 / 0 | 32 / 0 |
| Strict tables | 108/164 | 98/112 |
| Final logical | 2,598 | 2,072 |
| Logical gains / losses since second | 25 / 0 | 32 / 0 |
| TableXtract logical | 3,346 | 2,162 |
| Final logical tables | 106/164 | 96/112 |
| TableXtract logical tables | 139/164 | 101/112 |
| Exact decimal among attempts | 2,918/2,918 | 1,188/1,188 |
| Strict figure with parts | 2,576 | 1,085 |
| Arithmetic checks with residual | 20/90 | 5/32 |
| Swap hints | 0 | 0 |

All 25 gains in the original sample came from its first four transfer issuers. The alternate-layout group still had 325 strict and 319 logical matches out of 1,330. Apple and Oracle development retained 502 and 681 strict matches respectively. Each retained every logical match as well.

### Reproduce the last comparison

Use `tools/bench/record_external_visible.py` as `E` and run the preparation and parsing steps in fresh working folders for each scoring version. The available additional groups are `wm`, `bridge` and `additional`. Place source originals at the filenames printed by `sources`. For v2 insert `--visible` immediately after the script path in each call. For v1 omit that switch. Supply the second reader and the final reader for the comparison. Keep originals, receipts and third-party predictions out of the repository.

```sh
python3 "$E" --visible prepare "$group"
# Run the parser command from the first section to populate the raw directory.
python3 "$E" --visible score "$group" --records "$OLD"
python3 "$E" --visible score "$group" --records "$NEW"
python3 "$E" --visible cached "$group" --peer "$TX" --first "$OLD" --second "$NEW"
```

The cached comparison reports physical overlap between the two readers, logical overlap between them and logical overlap between each reader and TableXtract. In each `against_peer` entry, `first` counts matches unique to the selected Librarian reader and `second` counts matches unique to TableXtract. Its single-process batch uses the same local model and original HTML as the CLI comparison. Timings from the initial test apply to that test alone.
