Fresh text challenge    /    December 26, 2026

Scope

The frozen sample includes 50 FUNSD test forms, 36 historical image scans
and 36 multi-column pages from the olmOCR-bench source. In total 88 pages
have no extractable text layer. The latter two groups offer 108 positive
phrase checks and 203 reading-order pairs. See protocol.txt for definitions
of the normalized metrics. These are internal transfer diagnostics. No
competing vendor scores are available for this protocol.

Reproduction

Use a fresh folder containing these scripts. The source labels and PDFs
stay outside the archive. Downloads are pinned in fetch.py and lock.json.
The working system used Python 3.12.16, PyMuPDF 1.26.6, RapidFuzz 4.0.1,
NumPy 2.3.5, curl, Tesseract 5.5.0 with English data, PDFium and Linux. Set PDFIUM
to its shared library. Run from this directory. Set the executable names
to your own local builds. CPU 7 identifies one logical CPU on this host.
Use another CPU if needed. Times include CLI startup and file output and
depend on concurrent work. They are diagnostic timings.

    export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1
    python recreate.py
    taskset -c 7 python scorefresh.py baseline ../weight-opt --selective
    taskset -c 7 python scorefresh.py candidate ../new-opt --selective --control baseline
    taskset -c 7 python scorefresh.py fast ../new-opt --control baseline

Each output name is fresh. Keep control results and Markdown until the
paired scores complete. The command writes runs/NAME/results.json. The
frozen control is d77d3cc, selective OCR, no additional structure model.
The control digest is recorded in baseline.json. No raw outputs are
included in the kit. Exact reproduction requires the same image-to-PDF
conversion libraries and original source files. recreate.py checks each
input against the original manifest and fails if a digest differs.

The original overlap audit used python screen.py prior followed by
python screen.py prepare after fetching. It expects the earlier source
sets in their original sibling folders. It records counts and maximum
similarities, with no prior page embeddings in this kit. recreate.py
uses the pre-screened manifest to rebuild without these earlier inputs.
To audit from scratch, preserve the sealed kit, copy the .py files and
protocol.txt to a fresh folder, arrange the prior sources as in screen.py
and rerun fetch.py and the two screening commands. Run
python scorefresh.py --freeze on this copy. Compare lock.json and metadata
to the original files before assessing any new binary.

Paddle variant

To evaluate a local installation of the bundled CPU reader, use a
separate executable adapter. Leave scorefresh.py and its input lock
unchanged. Create an isolated, prepared library containing the correct
OCR model files and ONNX Runtime. Set LAB to its absolute path. This
example uses four logical CPUs. Adjust the mask and job count to match
the recorded profile. Do not run other jobs against this writable
library at the same time.

    python withlibrary.py --library "$LAB" --binary ../new-opt --out paddle-run
    taskset -c 0-3 python scorefresh.py paddle ./paddle-run --selective --control baseline --jobs 4

The wrapper replaces the initial --library option pair, then passes the
remaining arguments to the exact candidate binary. The results JSON
records the wrapper digest as binary. Consult paddle-run.json to match
that digest to the actual binary and engine file digests. Each candidate
needs a fresh wrapper name. Keep its binary and library unchanged until
the run ends. Confirm the selected engine separately when adding a new
OCR installation. The presence of engine files alone cannot establish
which reader ran. The generated wrapper contains absolute paths and
stays local to the machine.

Optional verification for a pure Paddle run. On Linux, restricting PATH
for the child process to a folder containing bash removes the Tesseract
fallback. Both the launcher and binary use absolute paths. Pin the
interpreter before restricting PATH. Check reported OCR page counts and
success on the two image-only groups after this run.

    mkdir no-fallback
    ln -s /bin/bash no-fallback/bash
    PY=$(command -v python)
    taskset -c 0-3 env PATH="$PWD/no-fallback" "$PY" scorefresh.py paddle-only ./paddle-run --selective --control baseline --jobs 4
