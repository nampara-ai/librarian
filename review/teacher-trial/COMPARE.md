# Offline review of table disagreements

Run these standard-library scripts from tools/bench using Python 3.11 or newer.

```sh
python3 compare_layouts.py first.layout.json second.layout.json
python3 -m unittest test_compare_layouts
python3 compare_exhibits.py EXHIBIT_QUALITY_OUTPUT EXHIBIT_PDF_AND_JSON_DIRECTORY
```

The first command compares two Librarian v2 PDF exports. Both must declare the same 64-digit source BLAKE3, page numbers and page dimensions. This checks metadata consistency. Verify original bytes and export integrity independently when provenance matters. The command reports structural labels, counts and coordinates. Malformed or incompatible inputs raise a generic error with exit code 2. Exit code 0 means the comparison ran.

The script pairs tables by their order among table elements on each page. Page numbers come from the export. Table index, anchor row and column start at zero. Changes to grid dimensions, occupied anchors, row and column spans, header roles or normalized cell text trigger `human_review`. Text normalization uses NFKC and removes whitespace. Cells containing numeric characters also retain token boundaries for comparison. When both exports carry identical page word strings and bounding boxes in identical order, word IDs reveal placement differences even if values repeat. Export both versions with `--words` to enable this check. Styles and small changes to cell rectangles are outside this test.

`agreement_unverified` means the compared grids matched. `unassessed` covers pages without comparable tables. Either state can hide a shared error. Human reviewers should verify consequential figures against the original source. No state selects a winning output or authorizes an automatic action.

## Single evaluation on existing synthetic exhibits

`compare_exhibits.py` checks the original PDFs against the truth directory and pairs the existing export folders from `exhibit_quality.py`. There are 48 source exhibits, each evaluated as a native PDF and a rasterized scan. The two renderings share truth. A page has a numeric error when any reference cell containing a numeric character differs at its exact coordinate after benchmark normalization. This includes dates and identifiers. Missing or multiple grids score as missing cells. A false alert means the specified output passed the numeric check and the pair disagreed.

| Rendering | Review alerts | Base errors flagged | Base missed | Base false alerts | Structure errors flagged | Structure missed | Structure false alerts |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Native | 14/48 | 12/14 | 2 | 2 | 11/13 | 2 | 3 |
| Scan | 36/48 | 31/32 | 1 | 5 | 15/16 | 1 | 21 |

Both outputs were exact on 32 native and 10 scan pages. Base alone was exact on 2 native and 5 scan pages. Structure alone was exact on 3 native and 21 scan pages. Both had grid errors on 11 native and 12 scan pages. Shared numeric errors escaped this comparison on two native pages and one scan page. The scan review load reached 75%. These results describe one synthetic collection. They do not establish deployment performance.

## Second synthetic collection

Run the same commands on the separate 72-document corpus with `--count 72`. This collection previously served as a frozen check for proposal placement. It had no role in designing the two-export comparison. Keep both renderings of each document together when interpreting results.

| Source | Review load | Base numeric caught | Base missed | Base false alert | Structure numeric caught | Structure missed | Structure false alert |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Native | 16/72 | 11/12 | 1 | 5 | 16/17 | 1 | 0 |
| Scan | 51/72 | 46/47 | 1 | 5 | 18/19 | 1 | 33 |

A false alert here means that the selected output agreed with the numeric reference on that page. One native page and one scan had a numeric discrepancy shared by both outputs that this check missed. For an audit trail, keep each source PDF, both layout exports, the report, and the reviewer's resolution in the client's approved storage. The report supplies page and cell coordinates. It contains no replacement values.
