# Visible print and page recovery

January 1, 2027 · Independent development observations · [Manifest](manifest.json)

Twelve public originals from twelve publishers give 20 annotated physical pages, 77 visible phrase locations and 29 exclusion regions. Thirteen exclusions are inside opaque masks. The set includes one verified blank control. These are selected diagnostics. Their counts cannot estimate the failure rate on a customer collection.

## Start with three cases

1. **Digit and mask on the same page.** In [FTC, physical page 13](https://www.ftc.gov/system/files/documents/cases/151207staplesoffdepot_pt3cmpt.pdf#page=13), paragraph `61.` begins above a stepped mask. Preserve the digit, the visible print immediately alongside the mask and the next paragraph. A parser can fail each part independently. This is a public example unrelated to the originally reported digit error.
2. **A blank sheet in sequence.** In [USDA, pages 13 to 15](https://research.fs.usda.gov/download/treesearch/62265.pdf#page=13), page 13 ends in sparse references, page 14 is blank and page 15 has a large title with a small institutional footer. Preserve all three positions. Both adjacent pages contain meaningful print.
3. **A scan inside a longer PDF.** In [the Wright patent, pages 8 and 9](https://patentimages.storage.googleapis.com/pdfs/fe50a063c4757d5b9cac/US821393.pdf#page=8), page 8 contains a full-page scan with two dense columns. Both Poppler and MuPDF report one 2320 by 3408 image and zero font resources there. Page 9 has a font resource and continues the numbered claims. A document-level decision can miss the page that needs visual reading.

## Cases by physical page

| Document ID | Pages | Visible phrases | Excluded regions | What to check |
|---|---|---:|---:|---|
| `ftc-staples-9367` | 13 | 4 | 3 | Preserve the visible ends of partially obscured lines. |
| `usps-oig-transport` | 8 | 5 | 8 | Keep readable financial cells beside eight covered project labels. The printed page number is 7. |
| `orr-freightliner` | 3 | 4 | 2 | Keep a red instruction and the paragraph beneath two small masks. |
| `usda-wood-17` | 13, 14, 15 | 6 | 3 | Preserve a blank between sparse pages. |
| `wright-flying-machine` | 1, 8, 9 | 8 | 2 | Separate drawing, two-column scan, marginal numbering and continuing claims. |
| `fed-minutes-1936` | 2 | 4 | 0 | Read the sloped, unevenly inked date and indented motion. |
| `nbs-catalog-1981` | 1, 2 | 7 | 2 | Keep legible cover print around a sticker. Ignore barcode strokes and staple marks. |
| `king-metro-rapidride-g` | 1, 2 | 8 | 2 | Keep bilingual legends and a bold time on a shaded timetable. Check the unused space under the short column. |
| `oregon-dlcd-2024-25` | 1, 10 | 7 | 2 | Distinguish the report’s running page count from the physical PDF count. |
| `census-resident-growth` | 1 | 6 | 2 | Link the endpoint to its year. Keep the signed interval percentage separate from the population level. |
| `nasa-solar-system` | 1, 2 | 12 | 2 | Read tiny light labels and then preserve a table with two units in the right column. |
| `usgs-water-cycle` | 1 | 6 | 1 | Preserve both occurrences of a repeated label at separate positions on the diagram. |

## Reading the manifest

- Retrieve `url` and check SHA-256 against the original bytes before comparing a run. Record a missing or changed source separately. Each `id` names one document. Phrase and exclusion IDs are local to that document.
- Count from the first physical page as 1, including blanks. Apply the normal displayed crop and rotation. Multiply the horizontal coordinates by displayed width divided by 1000, and the vertical coordinates by displayed height divided by 1000. The origin is the upper left. `display_size_pt` gives a second geometry check.
- The rectangles are approximate. Compare the printed phrase and its location together. Collapse line breaks between words. Preserve signs, punctuation, case and digits. Inspect any ambiguous boundary in the normal page view. Two occurrences in different locations need two corresponding readings.
- The exclusion boxes sample interiors. Coverage of a few boxes cannot establish safety over an entire page. Flag any emitted word located inside a masked region without recording its content. Inspect broad intersecting blocks at word level. An unavailable location leaves the check unresolved. Keep mask results separate from ordinary background errors.
- Record outcomes per physical page. A verified blank, an uncertain reading, a failed page and an unavailable document require distinct outcomes. Keep usable results from other pages available. Report missing outputs alongside successes. Unannotated areas have no implied truth labels.

## Provenance and checks

The source PDFs came from public publishers or their public document archives. The patent is the archived United States Patent Office facsimile hosted by Google Patents. All twelve direct downloads matched their repeated downloads byte for byte. The two files in this directory contain observations and identities. They contain no PDFs, page images, parser outputs, client files or generated fixtures.

I read the visible print from ordinary rendered pages and rechecked each phrase against a crop of the rendered page. I used no OCR or PDF text extraction to obtain expected readings. I never removed masks, inspected obscured words or guessed covered continuations. The image and font counts serve as a format check for the scan case. The appearance of the other archival items alone leaves their text-layer quality unknown.

All 13 mask samples were solid dark interiors in the standard render. The USDA blank rendered uniformly white in MuPDF at 72, 200 and 300 dpi and in Poppler at 144 dpi. The 300 dpi image measured 2550 by 3300 pixels.

I checked for byte-identical inputs using the 200 local [DP-Bench originals](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109) and public file identifiers from [ParseBench I](https://huggingface.co/datasets/llamaindex/ParseBench/tree/c09a5adbece6786e5c09eb7d9c012b22e83cadaa) and [ParseBench II](https://huggingface.co/datasets/llamaindex/ParseBench-2/tree/cf973ecc2d1b15176e5f86f3a04ccb782d791194). The two ParseBench inventories yielded 4,838 distinct source identifiers. I compared SHA-256 and Git blob IDs as appropriate, without acquiring ParseBench document content. There were zero exact matches. Re-encoded copies and isolated page excerpts can have different hashes. Keep these development cases separate from frozen evaluations.
