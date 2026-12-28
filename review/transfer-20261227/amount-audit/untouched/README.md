# Untouched publisher controls for the accounting audit

This cohort contains 12 full publisher PDFs, 277 pages, 5,221,670 bytes and 12 distinct normalized HTTPS hosts. The documents include water supplier accounts, land conservation financials, a library foundation audit and watershed organizations. The sample measures review workload, coverage and possible collateral changes. It has no exhaustive visual truth labels. A flag requires inspection before classifying it as a true or false alarm. An empty page report cannot certify an amount.

## Rebuild

Use a fresh working directory with Python 3.12, PyMuPDF 1.26.6 and curl. Set C to the directory containing this document and the checked-in manifest. The script reuses verified PDFs in the current directory's pdfs folder and downloads missing files over HTTPS. Keep PDFs outside version control. If the source digest changes, it stops. The manifest SHA-256 is `895cb60e1b2522c8322dc6dfeb697673723c278c49efb81ab696761f717bd029`.

```sh
python3 -B "$C/prepare.py"
```

Two independent downloads of all 12 sources produced identical bytes and page counts. Use the original files with no slicing, re-saving, text-layer editing or omission of scan-only pages.

## Selection and limits

An independent preparer froze 24 direct financial report URLs from public web search before acquisition. Search terms combined audit and financial statements with water districts, water supply corporations, conservation organizations, public libraries, land trusts and watershed alliances. This was a purposive search. Source URLs appear in the manifest, including retrieval failures. No detector output, amounts or page text entered the selection.

The source list digest is `8f4fb9ec25b830ef3b42e45c1bc7988b661721ee4bf1c4fff82936e2fef681aa`. To reconstruct it, combine both lists in manifest.json, sort by id, retain sector then url, and serialize with Python JSON, two spaces and a final newline. The replay checks the list and reconstructs the sample from the 18 eligible entries. Five requests failed and one response failed the PDF signature check. Do not replace rejected URLs with newly available files in this replay.

The initial screen rejected files over 2,500,000 bytes, files outside 5–62 pages inclusive and those requiring an opening password. The manifest's encryption criterion uses PyMuPDF's needs_pass. Public files that open normally can have owner permissions. The screen checked normalized hosts and hashes against prior Kepler source inventories and the separate hand-labelled sign trial. It lowercased hosts and stripped the leading www. A second check found no overlap against those lists. Related organizations and shared reporting templates can still occur.

Within each sector, order by source SHA-256 and break ties by input index. Take one source per active sector per round in the order water, land, library and river. Skip duplicate hosts and hashes and any source that would exceed the 400-page total. Stop after 12 selections. The selected sources comprise four water, four land, one library and three river documents.
