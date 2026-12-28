# Long-gap cash flow challenge

Salud Vital IPS S.A.S. published this single-column cash flow statement for 2025. The statement is on page 4 of the full report. The source appeared as an unselected public search candidate in the earlier nextreal collection. That panel used other issuers. The collector selected this additional page to measure unusually long gaps after observing failures on the earlier panel. Neither a production reader nor its predictions on this page informed the lock.

A full-page review and enlarged crop yielded all 27 amount positions in the column. There are 18 ordinary positive entries, three detached negatives and six independent dash placeholders. The three minuses align near the left edge of the column. The right-aligned empty entries carry dashes near the right edge. Each rectangle spans both potential sign and number positions. Preserve the printed amounts, including the one-unit discrepancy between the financing activity line and its subtotal.

| Negative | Gap between text boxes in points | Gap in text box heights | Gap in visible number heights |
| --- | ---: | ---: | ---: |
| First | 127.72 | 11.51 | 21.69 |
| Second | 134.76 | 12.14 | 22.89 |
| Third | 127.95 | 11.53 | 21.73 |

PyMuPDF reports the first digit box height as 11.10 points. For the ink measurement, render each target rectangle at 12 pixels per point in grayscale. Treat a pixel value below 128 as ink. Separate the isolated minus and number at 300 pixels from the left edge. Measure from the right edge of the minus ink to the first ink of the number and divide by the full ink height of the number. The three measured heights are each 71 pixels. This is a deliberately selected single source, with limited evidence for other layouts.

## Reproduction

Use Python 3.12 with PyMuPDF 1.26.6, Pillow, curl and Poppler pdftoppm 26.05.0. Run in this directory.

```sh
python prepare.py /tmp/long-pairs
cmp proof.json /tmp/long-pairs/proof.json
```

For offline replay, place the full original report at cache/l341.pdf under the destination. The script pins the labels and source with SHA-256, verifies the decoded page contents after isolation, and checks each visible label against its source text and damaged mapping. The page renders exactly as in the full source with MuPDF at 144 dpi. All 27 labeled strings change under the same injected mapping as the prior panel. A minus maps to V, a period to an at sign, a comma to a caret and parentheses to L and M. The recipe verifies unrelated objects and streams. The isolated original and damaged copies have identical 144 dpi renderings under MuPDF with color management on and off and under Poppler. Tool versions may affect exact replay digests.

Source URL, digest and one-based page number appear in truth.json. Rectangle coordinates are ordered left, top, right and bottom relative to the upper left in PDF points. Strip whitespace and normalize Unicode minus to ASCII hyphen. Retain grouping punctuation. Score standalone dashes separately.
