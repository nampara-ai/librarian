# Dense financial table controls

Five publisher reports cover 99 pages and 1,865,454 bytes. The reports come from Crafton Hills College Foundation, California Municipal Finance Authority, Cavvy Energy, Journey Energy and NexGen Energy. The manifest records URLs, SHA-256 hashes, sizes and page counts.

## Sampling

The search surfaced 76 links to financial reports, board materials and quarterly filings. Screening used publisher PDF availability, a 3,500,000 byte cap, 2 to 36 pages and visible accounting figures. A text-layer screen identified pages with parenthesized thousands, and a visual screen focused on closely spaced or ruled tables. An independent search of 328 input metadata files and 1,318 PDFs across prior and concurrent panels found zero host or exact file matches. Auditors, fonts and layouts may still recur. Three of five reports come from a single industry.

The annotator had reviewed earlier checker behavior on unrelated documents. The sources and visual truth were frozen before detector evaluation on this panel. The annotator manually read 48 amounts from 1.4 pixels per point page rasters. Exact coordinates use PDF points from the top left. Source pages are numbered from one. A separate text-layer check confirmed the transcription and cell alignment.

* Crafton Hills page 13 includes six small adjacent columns, separated dollar signs and double rules.
* Cavvy page 2 includes four columns of comparative income figures and per-share decimals.
* Journey page 4 includes four columns of negative operating cash flow adjustments and an adjacent positive subtotal.
* NexGen page 4 includes four columns with mixed signs immediately above a ruled subtotal.

The 48 labels cover 25 compact parenthesized negatives and 23 unsigned amounts. Four labels have decimal points. There are no distant minus signs in these cells. The sample is hand-selected and supports cell-level checks on the four named pages. Unlabeled pages support qualitative review of unexpected changes.

## Replay

Run `python prepare.py work` with Python 3.12, curl and PyMuPDF 1.26.6. The optional destination defaults to the current directory. The script verifies the manifest and truth, downloads the full unmodified reports to `work/pdfs/`, checks hashes and page counts, selects the labeled pages into `work/original/`, and writes `work/proof.json`.

Extraction uses PyMuPDF page selection within a copy of the publisher document. This preserves the original catalog. In an initial test, inserting a page into a blank PDF changed the Journey page raster. The final export requires identical source and isolated decoded page streams, 144 dpi RGB pixels, and text in every labeled rectangle. Different rendering versions can affect proof digests. Keep PDFs and page images local.
