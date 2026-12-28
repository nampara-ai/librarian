# ParseBench 2 financial development diagnostic

The public [financial tables directory](https://huggingface.co/datasets/llamaindex/ParseBench-2/tree/v2.19/financial_tables) and the Galileo document-family function at 50445e7f8e8527c0923d8937ad4cee34946b254f in tools/bench/frontier.py yield 165 one-page financial PDFs across 106 normalized filenames. This is a development cohort. A filename stem is an imperfect proxy for a publisher or source document. The original Galileo report gave a count of 32 pages without publishing a list of their identities. Membership of that historical subset remains unverified.

I filtered public file metadata to development PDFs before retrieving page contents. Main and v2.19 returned identical metadata for all selected pages. Every downloaded file passed the published size and repository object identifier check, including LFS hashes where applicable. I fetched no benchmark annotations. The 165 PDFs total 20,621,337 bytes. The SHA-256 inventory is in development.tsv. Use Python 3.10+ and curl with `python3 acquire_font_dev.py /path/to/scratch` for a development-only copy. The script verifies the pinned inventory and output bytes and leaves each publisher's PDF unmodified.

The screen in development.tsv was created independently from the pinned PDFium FPDFText_GetUnicode output and the PDF font dictionaries, using PyMuPDF. It is an exploratory breakdown chosen after inspecting text samples. Its groups have the following definitions, evaluated in order.

| Screen | Pages | Definition |
| --- | ---: | --- |
| tabular_digits | 4 | Font dictionaries include .tnum glyph names. |
| subset_high_control | 24 | A subset name begins with font000 after removing the PDF subset prefix. Over 3% of characters have codes below 32, excluding tab, CR and LF. |
| subset_low_control | 4 | Same subset convention with at least one such control and at most 3%. |
| private_use | 1 | Over 100 basic private-use characters. |
| other | 132 | Other pages. This group has no guarantee of correctness. |

The tabular-digit and two subset groups total 32 pages. The matching count is insufficient evidence to equate the screen with Galileo's original 32. It includes four pages with localized heading problems and readable amounts. The Raffles page exhibits a separate private-use issue. Each PDF appears once in the inventory.

## Visual checks

I compared page images with the bundled PDFium's per-position native output. The Home Depot page, thd-2026-08-14_page1.pdf, shows the exact first-phrase failure described by Galileo. In laon-2026-08-13_page1.pdf the Scotiabank mortgage opening balance row visibly contains 259, 349, 580 and 1,188 in its first four amount columns. Native output shows replacement characters and punctuation in their place. Renderings of the Raffles and Shell cases confirm a private-use output and partial title corruption, respectively.

Keep the original PDFs, native text and rendered evidence outside source control. The development checks cannot estimate performance on unseen layouts.
