# Standalone denomination transfer

Selection used printed annual headings in two cached 2025 filings from the [original screening archive](../instance_dots9/acquisition.json). The search retained candidate cash flow pages with parenthesized scale phrases and excluded earlier keyed source hashes and publisher IDs. Prior input manifests yielded no name hits on Freeport, McMoRan, Riley Exploration or Riley Permian. Both filings had previously been screened, with zero candidates for the earlier dots test. The page geometry supplies one standalone millions line and one standalone thousands line. Both reports use the same year sequence and the same first account label. This small purposive confirmation measures transfer to that layout.

Freeport-McMoRan Inc. is archive entry 28, PDF page 131. Riley Exploration Permian, Inc. is entry 54, PDF page 91. The [registration](inputs.json) pins original URLs and digests, single-page source keys, rendered checks, word bounds, annual heading and denomination positions, answer fingerprints and the reader policy before extraction. PyMuPDF and Poppler check the signed values through the [prior preparation](../instance_receipts10/prepare.py).

Run exactly one unqualified Net income lookup per full page through the incoming index and the selected index. Score all six annual positions against printed years, source words, value bounds and account bounds. Independently check that the issuer and denomination match the returned metadata and its context words inside the registered heading boxes. Require both native caption sources for fully verified numbers. Retain refusals in the denominator. Treat these two queries as a scoped confirmation. Full-statement coverage, other accounts, other units and multi-page source ambiguity remain unmeasured.

Use a fresh private WORK directory and new NATIVE directory. The earlier study's dependencies and official Fast binaries apply. Run from the repository root.

```sh
set -eu
umask 077
F=tools/bench/instance_receiptscale
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
bash tools/bench/forensic_witness/frozen.sh "$WORK" "$NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
python -B "$F/probe.py" "$WORK" "$NATIVE"
```
