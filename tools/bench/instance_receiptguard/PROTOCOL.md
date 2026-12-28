# Four-family issuer and scale check

Selection used public annual reports previously screened for dot leaders in [archive A](../instance_dots9/acquisition.json) and [archive B](../instance_dotrep9/acquisition.json). All four entries had empty candidate lists for that screen. The source search looked for cash flow statements with printed issuers, three consecutive years and a parenthesized scale on the year line or immediately below. Inspection included Old National and Alliant. The four selected examples provide both units in both positions, two fiscal presentations, four distinct first-account labels and two ways of setting negative amounts. All four initial row references passed source verification and were retained. No reader output informed source selection.

| Key | Family | Source / PDF page | Scale position | First numeric row |
| --- | --- | --- | --- | --- |
| u0 | PennyMac Mortgage Investment Trust | B 56 / 116 | Below, thousands | Net income (loss) |
| u1 | TE Connectivity | B 81 / 68 | Below, millions | Net income |
| u2 | Bank of Marin Bancorp | A 16 / 68 | Inline, thousands | Net (loss) income |
| u3 | Huntington Ingalls Industries | A 68 / 77 | Inline, dollar sign and millions | Net earnings |

Original hashes and publisher IDs had zero matches in 25 prior inputs.json manifests including both [scale-transfer](../instance_receiptscale/inputs.json) sources. Name scans covered PennyMac, Penny Mac, TE Connectivity, Tyco Electronics, Bank of Marin, Marin Bancorp, Huntington Ingalls, Ingalls Industries and Newport News Shipbuilding. This is a purposive sample from existing archives. Related templates can recur. The unit of evaluation is a single account in each of four complete pages. The test leaves all other rows and document-level entity boundaries ungraded.

[Registration](inputs.json) locks URLs, hashes, geometry, source keys, physical issuer, schedule, year and scale positions, exact first labels and reader policy. Prepare from full PDF bytes with the same dual-reader and render checks as [the original study](../instance_receipts10/PROTOCOL.md). The [probe](probe.py) performs an unqualified first-row lookup on the incoming index and on the frozen selected index. It retains refusals, grades 12 year-specific amount claims against signed source evidence and checks the account, issuer and scale against native words in the registered boxes. Report the 4 issuer and 4 denomination tests separately. A separate proposed recovery arm requires separate reporting. Preserve these original measurements.

Use a private empty WORK directory and a new NATIVE directory. From the repository root run the following commands. Raw native layout hashes include run-specific paths and timings.

```sh
set -eu
umask 077
F=tools/bench/instance_receiptguard
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
bash tools/bench/forensic_witness/frozen.sh "$WORK" "$NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$F/probe.py" "$WORK" "$NATIVE"
```
