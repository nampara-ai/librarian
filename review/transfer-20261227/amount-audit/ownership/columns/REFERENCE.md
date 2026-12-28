# Review of printed numbers

Run `librarian audit-digits FILE --amounts --cells --pdfium PATH` with the same options as before. The output format is unchanged. See the [command guide](../../../../../docs/PRINTED_NUMBERS.md) for usage, output and limitations.

A sign may precede a currency unit. Repeated numeric columns can support a detached minus when the adjacent percentages independently show the same pattern of signed and unsigned rows. In a fully ruled box the reader also checks for a single printed minus on a separate baseline. Conflicting claims are withheld.

The `ownership` field can now contain `columns` for a detached minus supported by other rows or `wrapped` for a separately printed prefix in a closed field. Currency characters keep their own indices. The character list is in reading order. Inspect the original and its neighboring cells before relying on the amount.

## Reference insert

The following zero-context patch adds that description to the top-level and packaged references on the matching base. The option syntax and output fields in those references remain current.

```diff
diff --git a/README.md b/README.md
index 1d68fe3..89f21fa 100644
--- a/README.md
+++ b/README.md
@@ -268 +268 @@ With `--amounts`, each finding gives the raw characters in a compact run, a prop
-Add `--cells` to `--amounts` for an experimental local check of sign ownership. It groups glyphs by baseline. Printed rules and neighboring rows help separate adjacent amounts. Each returned cell gives estimated bounds in points, evidence for the side edges, PDFium character indices and sign indices. Changed spellings appear in `findings`. Each page also lists `unchanged` readings, which can contain sensitive data. The audit counts ambiguous candidates it withholds. It can miss marks and assign a sign to the wrong cell. Inspect both neighboring amounts before using a reading. It writes no financial records.
+Add `--cells` to `--amounts` for an experimental local check of sign ownership. It groups glyphs by baseline. Printed rules and neighboring rows help separate adjacent amounts. A sign may precede a currency unit. Repeated numeric columns can support a detached minus when the adjacent percentages independently show the same pattern of signed and unsigned rows. In a fully ruled box the reader also checks for a single printed minus on a separate baseline. Conflicting claims are withheld. Each returned cell gives estimated bounds in points, evidence for the side edges, PDFium character indices and sign indices. Changed spellings appear in `findings`. Each page also lists `unchanged` readings, which can contain sensitive data. The audit counts ambiguous candidates it withholds. It can miss marks and assign a sign to the wrong cell. Inspect both neighboring amounts before using a reading. It writes no financial records.
diff --git a/docs/PARSING_FOUNDATION.md b/docs/PARSING_FOUNDATION.md
index e0fb0cd..fde839f 100644
--- a/docs/PARSING_FOUNDATION.md
+++ b/docs/PARSING_FOUNDATION.md
@@ -13 +13 @@ With `--amounts`, each finding gives the raw characters in a compact run, a prop
-Add `--cells` to `--amounts` for an experimental local check of sign ownership. It groups glyphs by baseline. Printed rules and neighboring rows help separate adjacent amounts. Each returned cell gives estimated bounds in points, evidence for the side edges, PDFium character indices and sign indices. Changed spellings appear in `findings`. Each page also lists `unchanged` readings, which can contain sensitive data. The audit counts ambiguous candidates it withholds. It can miss marks and assign a sign to the wrong cell. Inspect both neighboring amounts before using a reading. It writes no financial records.
+Add `--cells` to `--amounts` for an experimental local check of sign ownership. It groups glyphs by baseline. Printed rules and neighboring rows help separate adjacent amounts. A sign may precede a currency unit. Repeated numeric columns can support a detached minus when the adjacent percentages independently show the same pattern of signed and unsigned rows. In a fully ruled box the reader also checks for a single printed minus on a separate baseline. Conflicting claims are withheld. Each returned cell gives estimated bounds in points, evidence for the side edges, PDFium character indices and sign indices. Changed spellings appear in `findings`. Each page also lists `unchanged` readings, which can contain sensitive data. The audit counts ambiguous candidates it withholds. It can miss marks and assign a sign to the wrong cell. Inspect both neighboring amounts before using a reading. It writes no financial records.
diff --git a/docs/RUST_FOUNDATION.md b/docs/RUST_FOUNDATION.md
index 1c68689..74c456c 100644
--- a/docs/RUST_FOUNDATION.md
+++ b/docs/RUST_FOUNDATION.md
@@ -918 +918 @@ With `--amounts`, each finding gives the raw characters in a compact run, a prop
-Add `--cells` to `--amounts` for an experimental local check of sign ownership. It groups glyphs by baseline. Printed rules and neighboring rows help separate adjacent amounts. Each returned cell gives estimated bounds in points, evidence for the side edges, PDFium character indices and sign indices. Changed spellings appear in `findings`. Each page also lists `unchanged` readings, which can contain sensitive data. The audit counts ambiguous candidates it withholds. It can miss marks and assign a sign to the wrong cell. Inspect both neighboring amounts before using a reading. It writes no financial records.
+Add `--cells` to `--amounts` for an experimental local check of sign ownership. It groups glyphs by baseline. Printed rules and neighboring rows help separate adjacent amounts. A sign may precede a currency unit. Repeated numeric columns can support a detached minus when the adjacent percentages independently show the same pattern of signed and unsigned rows. In a fully ruled box the reader also checks for a single printed minus on a separate baseline. Conflicting claims are withheld. Each returned cell gives estimated bounds in points, evidence for the side edges, PDFium character indices and sign indices. Changed spellings appear in `findings`. Each page also lists `unchanged` readings, which can contain sensitive data. The audit counts ambiguous candidates it withholds. It can miss marks and assign a sign to the wrong cell. Inspect both neighboring amounts before using a reading. It writes no financial records.
```

## Second trial

Open fields require corroboration before assigning a distant minus. A recurring dash in a neighboring column can be a placeholder. Two other rows can support a wide currency prefix. A faint period needs ink and repeated clear matches within the row. The angle check accepts an upright baseline within one degree of a full turn. The cell audit now uses digit specimens even in its default mode and can propose repeated reciprocal digit substitutions in one font. A digit implicated in a one-way disagreement can withhold the entire field. The audit requires additional rendering and still limits the number of inspected digits per page. Examine the proposed members on the source page. Ambiguities, dates, nonmonetary text and damaged digit mappings still require review.

## Distant signs and digit groups

A plus or minus directly adjacent in the token sequence can block the reading of an unsigned amount even outside the proximity search radius. Independent paired columns can resolve an otherwise distant minus. Spaced runs that could be thousands groups with no visible divider are withheld together. Neighboring valid amounts can also be withheld by this check.

## Independent numeric endpoints

In cell review, an unresolved distant dash can stand at the end of a separate numeric column. Require at least two nearby baselines with numbers ending at the dash position and at least two supporting the amount position. An overlapping numeric run spanning the two positions vetoes this evidence. The reader can then report the adjacent amount with its own members. It never converts the dash into zero. Check the page where two plausible interpretations share the same alignment.

## Physical columns

Cell review also checks regularly spaced interruptions in a vertical divider. Independent numeric endpoints can identify a standalone dash. The neighboring amount can then remain available. Parallel signed and unsigned rows can establish a recurring prefix in two adjacent fields. The ownership value is `parallel`. The value `reversed` requires a separate printed prefix placed to the left but encoded after the number, corroborated by a second baseline and plain rows. These are review proposals. Column alignment can recur in unrelated fields. Verify the original ink and adjacent balances before use.

A `padded` proposal requires a separate text object containing the printed mark and explicit spaces, along with other signed and plain rows. An ordinary gap does not qualify. A description overlapping the sign in text order can cause the reader to withhold the amount. Check the printed cell before using the proposed sign. See [the grid trials](grid/README.md) for the exact limitations.

## Padded signs and incomplete bands

An `object` prefix belongs to a single PDF text object that starts with the mark and a space. Its complete numeric body ends at an independently repeated column position. A `sequence` requires two adjacent prefixes, consistent pitch, a left boundary, a second signed row and two plain rows. A vertical rule between a mark and its digits prevents either assignment. A distant dash following a signed field can remain unassigned if the field already has a padded prefix and two other rows show a separate dash lane. The following field still requires its own evidence.

At most 64 positioning probes run per page. A painted space must precede a potential digit to spend one. Tables with repeated vertical dividers also use Brunel's printed grid on the existing grayscale render. A candidate within a unique band is withheld if it omits another recognized sign or digit there. Open tables may return no bands. Grouping by text object and repeated spacing can still join unrelated fields. Check the sign, adjacent entries, digit count and unit at the source.

One printed frame can cover several amounts and an account label. A recurring gutter limits the completeness check on that side of the amount. An isolated gap does not. The check ignores a hyphen flanked by ordinary words. A sign or digit still inside the field can veto a partial reading.

## Competing signs and headings

After the grid votes, check each rightward `parallel` or `sequence` assignment against text-only headings and other rows in the local grid. A label over the dash and a different label over the amount support separate columns. An amount ending in the dash column can disprove ownership even on a row that lacks both expected amounts. Two distinct headings at the paired amount endpoints plus an intervening text line can separate a second table whose row lacks this amount endpoint. A vertical gap alone gives no exemption. Equally spaced dash and amount pairs with no supporting pair of headings remain ambiguous.

Each `disputed_signs` entry names the attempted rule and the first conflict. Inspect the page at `sign_index`, `body_index` and, when present, `witness_index`. The latter points to the label or competing value. A disputed mark can withhold a neighboring value too. These indices identify source glyphs. Headings with digits, single-letter labels, distant rows, uneven fields and aligned captions from a continuation can still defeat this check.
