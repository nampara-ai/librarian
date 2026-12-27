Pale paper recovery experiment, December 26, 2026

This directory is an independent synthetic diagnostic and a standalone prototype. The published benchmark numbers and the production parser exclude this preprocessor. Read protocol.txt for the frozen design and endpoints.

recover.py takes a raster image and produces a separate OCR view. For initial use, choose a PNG destination.

python recover.py page.png ocr-view.png

The script estimates the local paper background from a smoothed neighborhood maximum, checks residual ink against background noise, requires repeated rows of letter-sized connected components, and expands the available dark-ink signal. All measurements concern luminance. Dimensions stay unchanged. The script abstains on unsupported dimensions, dark paper, excessive or weak contrast, implausible coverage, excessive clutter and insufficient row evidence. Save original color documents separately. The output view is for recognition. Pixel provenance and all review decisions should use the original source. Diverse real pages, watermarks, photographs and low-resolution text require separate testing.

Reproduce the complete comparison on Linux in a fresh folder. Copy prepare.py, evaluate.py, recover.py and protocol.txt into it. Use the Python and package versions in lock.json plus rapidfuzz. Install Liberation Sans, Serif and Mono regular and bold TrueType fonts under /usr/share/fonts/truetype/liberation/. Set LIB_BIN to the path of the Librarian binary, PDFIUM to the shared PDFium library, ENGINES to the local Librarian engines folder. Asset and binary hashes are in the original lock. The recorded runner uses logical CPU 8 and a single job. On another machine, change the affinity in the copied scripts and commands together and record a new lock. Do not overwrite the published lock.

export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 MKL_NUM_THREADS=1 RAYON_NUM_THREADS=1
taskset -c 8 python prepare.py
taskset -c 8 python evaluate.py lock
taskset -c 8 python evaluate.py run

Check manifest.json against the frozen source manifest. The selected data are all synthetic, one uncompressed raster per PDF, with no text layer. The first OCR batch uses every original, the next uses changed images only, and unchanged input digests reuse the original results. The parent process and the OCR worker inherit CPU affinity. Timing depends on shared host load. The manifest has all texts, degradation groups and image hashes. The two positions in no_text.false_pages refer to original inputs and selected views respectively.
