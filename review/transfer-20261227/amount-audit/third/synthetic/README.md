# Paired entries with variable mark spacing

Seed 734818002013421. Five new page designs each place ten adjacent pairs. Seven metadata variants reuse each page's ink, giving 100 source placements, 35 PDFs and 700 target observations. Across the 85 nonzero source placements, every absolute value is unique and distinct from the two preceding authored panels. The other placements are five unsigned zeros, five parenthesized zeros and five standalone dashes. Each page has five parenthesized entries, three leading negatives, three trailing negatives, three explicit positives, five unsigned entries and one dash. Fractional precision ranges from zero to three places.

Bus uses Inter and seed uses Poppins, both with decimal commas. Postal uses Cormorant Garamond, quarry uses Montserrat and trade uses Roboto, all with decimal points. Type ranges from 7.8 to 16.75 points. Postal and seed have a vertical divider between each pair. Quarry uses a divider on two rows. Bus and trade leave the boundary open.

## Geometry

Use `generate.spacings(design, i)` for zero-based index i in the ordered targets array. Adjacent indices 2r and 2r+1 form pair r, left then right. Return values are band index, adjustment in thousandths of an em and inter-entry gap in points.

The five inclusive adjustment bands are [-34,-9], [33,154], [281,492], [570,897] and [1030,1730]. The PDF applies the adjustment after a leading sign or opening parenthesis and before a trailing minus or closing parenthesis. Negative adjustment tightens that interval. Unsigned numbers and standalone dashes ignore it. Each page uses 4.5, 6.5, 9.5, 18 and 49 points twice between nominal entry edges. Glyph side bearings affect visible gaps. Some signs sit nearer the neighbor than their assigned digits. Authored target rectangles have 1.6 points of horizontal padding per side and never intersect. Their membership records intended ownership even when the visible row is ambiguous.

## Evidence and scope

The inventory preserves literal punctuation and strips spaces from mapped metadata. Counts of altered entries per 100 are clean 0, comma/period swap 95, sign substitution 75, erasure 100, intrusion 100, face-specific substitution 89 and combined digit/mark shift 100. Total changed 559, unchanged 141. The proof records exact substitution tables, font hashes, stream hashes, PDF digests and renderer evidence. The verifier checks both inventory locks, all raw character centers with inferred spaces disabled and MuPDF and Poppler render hashes at 144 dpi. Generation also checks mark ink at 288 dpi.

These are synthetic, known-window stress cases from a shared writer. Repeated variants share their source geometry. Layout, size, locale, font and spacing vary together. Results measure this panel and cannot estimate document prevalence or resolve every visually ambiguous row.

## Reproduction

Use Python 3.12.16 with assertions enabled, PyMuPDF 1.26.6, fontTools 4.61.1, pdftoppm 26.05.0 and pdftotext 25.03.0. Install the exact TrueType files under /usr/share/fonts/truetype using the relative paths and hashes recorded in proof.json. Set E to the panel directory and WRITER to digit-audit/synthetic/generate.py with SHA256 df3625f89c1554356ce9ac968680d9bf32f68620ea2f4c7952a3828a421a441e. Generate in a fresh scratch directory. Font subsetting and rasterization depend on package versions.

```sh
python3 -B "$E/generate.py" "$WRITER" corpus
python3 -B "$E/verify.py" corpus
```
