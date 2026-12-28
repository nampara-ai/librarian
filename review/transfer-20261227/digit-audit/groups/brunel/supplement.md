# Additional grouped heading checks

The 10 public reports (411 pages, 345 tables) and 165 financial development pages (299 tables) returned identical Markdown and reconstructed document JSON across revisions. These extra files check for changes without assessing correctness. The full results in results.json include the primary.json entries. Reuse the same replay procedure with fontblind and fontbench included.

All 1,368 page projections tied on Markdown, including repeated source pages. Across 1,313 reconstructed tables per revision, the paper on page 9 recorded the one metadata change described in brunel.md.

## Second snapshot

Brunel's [21b00ed](https://github.com/nampara-ai/librarian/commit/21b00ed7a8c18fc4b251446c691a040dde038c39) adds handling for blank corners and repeated periods. We ran the [48 paired tables](paired-second.json) again. The same 1,328 of 1,776 exact links, 112 of 144 blanks and 28 of 48 exact tables passed. Four tables changed bounding boxes, evidence or confidence. No cells or Markdown changed. This second revision was checked on the paired tables and the small grouped tests. The large 1,368-projection comparison above applies to the first revision.

We also reran [all seven new grouped designs](second.json) with the same prepared inputs and the 21b00ed layout modules. Every association count matched 9f46974. The key grouped denotes the three targeted designs and groupblind denotes the four-design follow-up. To check this, repeat the parent and candidate run in a new folder with BRUNEL pointing to 21b00ed, and compare the candidate totals in each output. The generic scorer labels its second executable 9f46974.
