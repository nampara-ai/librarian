External heading and formatting checks
26 December 2026

Protocol and source selection are in protocol.txt and rendered.txt. This folder carries locked manifests, measurements and research scripts. Public page downloads and OCR assets stay separate. Only the fixed pages in the three manifests are needed for a replay. The selection scripts show the sources and duplicate checks performed with earlier comparison sets. Those earlier sets are unnecessary for the replay command.

Use Linux with Python 3.12, numpy 2.3.5, scipy 1.17.0, PyMuPDF 1.26.6, RapidFuzz 4.0.1, and curl. The lock checks the PDFium shared library, all files inside optical-lab/engines, the input file bytes, PyMuPDF version, generators, scoring code and protocols. Use the same dependent libraries and parser assets. Public source access can vary. Source byte changes, different PDF writer versions and changes in the local assets invalidate the original locks. Do not run Python with assertions disabled.

Create an empty scratch directory with the installed selective OCR assets under optical-lab/engines, the PDFium library available via an absolute PDFIUM environment variable and a missing-ts/ folder containing a symlink to /bin/bash as its only program. Copy the .py, .json, .txt and .sh files at the top level of this folder to newhold5/ in that scratch directory. Exclude the recorded result subdirectories from this copy. Supply two externally built executables. In this example the prior release is safe-opt, and candidate-opt is the executable to check. The baseline has source revision 10efe327c5b42fdbaca23f3aa4fdde3f87fbfc68. Use fresh output directories. The exact lock uses the original assets. Both supplied executables should be production builds compatible with this CLI.

From the scratch directory run these commands.

export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 PYTHONDONTWRITEBYTECODE=1
taskset -c 4,5 python newhold5/replay.py
taskset -c 4,5 bash newhold5/both.sh baseline "$PWD/safe-opt"
taskset -c 4,5 bash newhold5/both.sh candidate "$PWD/candidate-opt"

Select any two available logical CPUs if affinity 4 and 5 is unavailable. These checks record elapsed times for operational diagnostics. Parallel activity elsewhere on the host can influence their runtimes. For representative speed estimates use the separate timing experiment. The score summaries include the binary hash. Compare those hashes with your own build before reporting results.

The native arm comprises 33 fresh pages from nine arXiv source documents. It retains native text and may invoke additional OCR on pages containing figures. The rendered arm repeats those same 33 pages after rasterization. Its title and typography targets are identical. The bare arm uses 46 fresh English OmniDocBench pages from 46 source groups, with 35 positive pages and 11 negative pages. Labels describe the independent references and the absence of a match can reflect partial annotations. Each arm has a separate result file and interval. Their rates must stay separate. Small cluster counts, especially for the native and rendered arms, limit confidence in transfer to other document types.
