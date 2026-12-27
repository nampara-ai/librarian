External headings    /    26 December 2026

See protocol.txt. All score changes must be computed with paired inputs. The first profile key is baseline. The second is candidate. Use the raw-opt executable built from 903197c for the baseline. The manifests supply versioned source URLs, single-page indices, label strings and recorded hashes. The distribution contains only code, metadata and aggregate summaries. The prior-sha256.txt digest identifies the screening matrix previously built by the fresh-text kit using screen.py. This diagnostic only reads the aggregate matrix. Individual public benchmark cases remain outside the study. The replay command uses the frozen selections directly and skips initial screening.

Exact source paths used for selecting the scanned sample
https://huggingface.co/datasets/opendatalab/OmniDocBench/resolve/aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec/OmniDocBench.json
Annotation SHA256 a45cd84b04ad8b793e775089640e6b681209abea33ead54c1828ddca35fae496
Previous 48 entries as selected by the earlier omni/pick.py, ground.json SHA256 0998fc40f1de97abafb6ef16909e8fe2f0b2ec1c511d10478db945afacabb6ac
Tesseract 5.5.0 English data SHA256 7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2

Requirements
Linux, taskset, curl, English Tesseract, Python 3.12, PyMuPDF 1.26.6, numpy, scipy, rapidfuzz. Export PDFIUM as the path to the local shared library. Edit the taskset CPU indices in the launcher for machines with a different affinity list. Every parser batch has at most two workers.

Full replay in a new folder
python replay.py /absolute/new-folder
cd /absolute/new-folder
for g in native searchable
do
  bash profiles.sh "$g" freeze
  bash profiles.sh "$g" baseline /path/to/old/librarian
  bash profiles.sh "$g" candidate /path/to/new/librarian
done

If a pinned input download fails or differs, replay stops. Input digests can change when PDFs are regenerated. The sources and article/page selections in this replay must match. Compare both binaries in one fresh run with a single locked input set. The report files under native-baseline, native-candidate, searchable-baseline and searchable-candidate contain aggregate observations. Results from distinct groups should stay separate. Explicitly report the OCR-off route and the use of an externally generated text layer for the scan group. The prior 48 diagnostic, external scans and native tasks do not produce vendor-comparable scores.
