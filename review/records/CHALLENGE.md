# Sparse ruled ledger test

The [generator and scorer](../../tools/bench/record_challenge.py) use a fixed seed. We locked the challenge PDF bytes and answers before parsing the files and testing the second reader. The answer digest is `baa97e145fab28f712c400faa251babc55ab930ba9ec48dafd62e216cd11517a`. The run produced aggregate scores. The experiment is a targeted test of the stated geometry assumptions. Its results describe this generator.

The 30 primary pages each have one bold header row, a left stub, two or three amount columns, continuous vertical rules and no internal horizontal rules between data rows. Each entry has at most one amount. The layouts vary in dimensions, font, number of entries, gap size, numeric notation and order of drawing objects. Fourteen pages include a label with no amount. Twelve pages include one or two amounts printed exactly halfway between labels. All 374 aligned amounts require exact links. The 18 displaced amounts must remain unlinked. Full success requires each displaced amount to appear in the unresolved list as well. A missing table keeps every expected link in the denominator.

A link is the ordered text of the row label, leaf header and amount at the specified source word indices. Each amount, label and heading is unique within its role on the page. For ordinary records the script follows the label column, the amount cell in the same row and the final header anchor on that column. All three texts must match the corresponding word lists. The ordinary count covers single-word amounts and uses the raw cells, independent of decimal interpretation. The script checks file digests and validates word indices. Every emitted band link counts, including duplicates. The reader provides a review view. A correct extra link in this test leaves the original layout in place.

## Results on 2026-12-27

The Linux debug runs used one CPU per command, PDFium 8066 and native PDF text. The parser SHA-256 was `25cc1d6d8d64d5c17ac028ceda94346ce4ae31e3caf7842ad87ab7f61ba1a7e8`. The reader SHA-256 was `77b4a9c7c28284db287aab10aed3bd5e2f3aad0ed8f3057f92aa1245a6fddd3f`.

| Primary measure | Count |
| --- | ---: |
| Detected tables | 30/30 |
| Ordinary exact associations | 351/374 |
| Additional exact associations in the band view | 23 |
| Ordinary exact associations absent from band view | 0 |
| Exact band associations | 374/374 |
| Wrong or duplicate band associations | 0 |
| Displaced amounts explicitly unresolved | 18/18 |
| Pages with every link and abstention correct | 30/30 |

The ordinary rule yielded 31 other candidate associations. This count combines mismatched links and any proposed links to displaced amounts. The band view emitted 374 links. Each matched exactly. The original layout and ordinary records remain available for review.

Six further pages tested boundaries of the method. On the three with a partial vertical rule, the ordinary reader recovered 41/41 aligned links. The band view produced eight correct links on one page. It produced no links on the other two. On the three pages with wrapped labels, the original parser identified one table. The band view emitted no links and no explicit unresolved list for the 40 printed amounts. A missing band leaves the ordinary review workflow in effect. These controls are reported separately. The challenge uses native text and unique amount strings per page. Unpaired labels are outside the score.

## Reproduce

Use the environment and paths from [the main PDF test](PDF.md). Use a fresh scratch directory outside the checkout. Set `PARSER` to the original frozen records build and `READER` to the build with the band option.

```sh
set -eu
python3 "$B/record_challenge.py" sparse
"$PARSER" --library "$PWD/library" parse sparse/pdfs -o sparse-layouts \
    --pdfium "$PDFIUM" --create-output --words --furniture --jobs 1 --json >parse.jsonl
python3 "$B/record_challenge.py" sparse --layouts sparse-layouts --records "$READER"
```
