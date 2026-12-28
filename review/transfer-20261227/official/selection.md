# Official publications sample

Eight publications from eight jurisdictions, with one page and one named data block chosen in each. This convenience sample was selected for variety in column layouts and for verifiable period comparisons. It favors public, digitally generated PDFs with readily readable text layers. The sample provides 96 rows, 192 numeric cells and 16 period labels. Rows from a given document share the same table design.

## Procedure

I searched for public fiscal and statistics publications, downloaded 20 candidate URLs and inspected their layouts independently of Librarian. Fourteen downloads yielded PDFs, including one duplicate. The attached attempts.tsv records the download outcomes and screening decisions. I used Poppler pdftotext -layout to identify and transcribe each block. I manually verified every selected page against a pdftoppm rendering. No Librarian results were available to the labeler. I locked the labels and source PDF hashes in freeze.sha256. I made no changes to the locked labels during rendering review.

Page numbers are physical one-based indexes into the original publisher PDFs. The reported periods preserve the printed year, with the month included when relevant. Each primary label is unique inside its selected block. Label transcription joins wrapped lines, omits dot leaders, footnote markers and independent row codes, and preserves printed spelling. Numeric transcription retains signs, parentheses, decimal places and digit grouping. The Irish permits table leaves its earliest cells blank in several lines. Its two rightmost year columns are complete. The New Zealand monetary block excludes three repeated GDP percentage subrows.

For the UK sample, use the first 12 rows under Resource DEL. Resource AME later repeats the departments on the same page. In the US sample, the first two monthly rows recur later in a separate three-month block. The Japan sample uses the English country field and December visitor counts. The annual group repeats the same year headings with a different month range. The rendered Hong Kong head codes reveal extra digits in the text layer, so the printed names serve as the primary labels.

The evidence applies to the selected pages, labels and two period columns. Full-document recall, unselected rows, scans, hidden training exposure and robustness to arbitrary PDFs remain outside this sample.

## Attribution

Each source URL is recorded in truth.json and attempts.tsv. The Japanese visitor figures are credited to JAPAN NATIONAL TOURISM ORGANIZATION (JNTO). The South Africa Department of Tourism table credits Stats SA International Tourism Report, December 2024 and tourist arrivals data cuts. The Irish table credits CSO and DETE.

## Reproduction

Use Python 3.9+, curl and Poppler pdftotext 25.03.0. Run `python3 rehydrate.py /path/to/scratch` inside the evaluation environment. The script downloads the original eight public documents, checks each digest, reconstructs the rows and headers from annotated line and character ranges and checks the resulting bytes against the independently frozen truth.json. Existing files must match. The labels remain separate from the program under test. Clean HTTPS retrieval and offline reconstruction both passed. Poppler emitted two font-weight warnings. The resulting labels matched the frozen digest.

A read-only check for source identity examined tracked filenames, Git object IDs and tracked nonbinary content for each source URL, raw and decoded basename, SHA-256 digest, Git object ID and host domain with any initial www. removed. The two tested revisions 005f9d4 and 894abf5 have no file identity matches. Both contain a BLS employment cost release benchmark from June 2025 in tools/bench/record_pdf_bls.py. Our November 2026 BLS Employment Situation release shares the publisher and has a distinct document ID and digest. The other seven host domains were absent. Excluding the BLS document leaves 81 rows and 162 cells. Untracked fixtures, older history, other branches, private workspaces and model pretraining fall outside this check.
