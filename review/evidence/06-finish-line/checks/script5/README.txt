Operator-reviewed OCR pack suggestion

This optional helper addresses a specific routing problem. A batch of Bengali or Sinhala documents may contain too little dependable automatic text for the regular script detector. The operator supplies a PDF or a set of PDFs believed to share one writing system. The helper examines visible pixels in up to six evenly spaced pages, independently tries two local packs on a short strip and reports support counts. It never reads the hidden transcript for classification. It does not change files or trigger another parser pass. The ordinary Librarian paths incur zero overhead.

Requirements

Python 3.12, PyMuPDF 1.26.6, Pillow, numpy 2.3.5 and Tesseract with both ben and sin data plus standard TSV configuration. Set TESSDATA_PREFIX if these packs are outside the normal data directory. The tested installation used the same artifacts as checks/readings and local single-threaded Tesseract. On Linux select one available CPU. A shell example follows.

export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1
tesseract --list-langs
taskset -c 8 python recommend.py batch.pdf
taskset -c 8 python recommend.py page1.pdf page2.pdf page3.pdf

An abstention returns a null suggested_pack and action abstain. A positive result asks for manual review. A single page can receive a vote. The recommended entry point requires at least two sampled pages, with every sampled page supporting the same pack. The separate advisor.py implements the study policy. It used majority support and zero contradictory positive votes. In its smoke test, three Bengali pages could cause a suggestion in a batch that also contained a Thai page. The stricter entry point suppresses this suggestion. All supplied PDFs are opened to count pages. Input order determines the evenly spaced samples. Pages within a mixed batch can evade sampling or yield abstentions. Treat any proposed pack as a candidate for comparison on a copy. Verify the actual script, check important names and quantities and use a fresh output directory if testing the known-language/read-batch.sh wrapper. Preserve the standard reader for other scripts. The Bengali writing system can also represent other languages. Correct identification of a script alone cannot establish the correct language or document content.

Scope and limitations

The candidate set covers two packs. The helper can fail to identify the script of short, rotated, sparse, handwritten, low-contrast or heavily tabular pages. Confidence scores from different readers are uncalibrated. The tool makes no correction to any document, including pages where the alternative would clearly be preferable. The synthetic script families each provide four pages per source. They use related typography and limited linguistic variety. Before enabling this on a customer batch, verify the hint on independent samples. Treat public forms, native pages and computer-generated scans separately. This is a research utility for local trusted inputs. Page raster dimensions are bounded. Complex PDFs can still demand substantial memory.

Methods and replay

Read protocol.txt. Rebuild script4/inputs, bilingual4/input and unseen4/inputs from the adjacent manifests and their data instructions. The command must be run in a scratch directory whose sibling data groups and manifests use these exact names. Keep this folder's programs together. Save the original results elsewhere. Run from the folder containing this file.

sha256sum --check SHA256SUMS
for name in script4 bilingual4 unseen4
do
    taskset -c 8 python measure.py "$name"
    taskset -c 8 python results.py "$name"
done

The original measurement command saves a private confidence cache in a new scratch file with extension .cache. It never reads a reference label. The scoring command opens the cache before the source manifest and discloses only group aggregates. File and source hashes detect differences in bytes. A full batch grouping is used for the four-page synthetic languages. The larger real groups contribute individual false-vote counts only. A null batch value for any group above six pages means the group was not aggregated. Times cover the full challenge with every page sampled. Output rates on a typical multi-page batch reflect at most six page reads. Process and child peak RSS are reported separately. Neither one is a system-wide peak.

As a check on the original policy, run python selftest.py and then taskset -c 8 python smoke.py. The latter uses the existing synthetic scripts to combine anonymous four-page PDF batches in a temporary folder. It includes homogeneous Bengali, Sinhala and Thai, a conflict with two positive language votes on each side, and a mixed batch of three Bengali pages and one Thai page. The original policy counts an abstention toward the majority denominator. A supported majority can coexist with abstention on an unsupported script. When individual languages may differ, keep the standard reader and split the batch first.


For the stronger post-study review rule, run sha256sum --check STRICT_SHA256SUMS and taskset -c 8 python strict_test.py. This exercises the application entry point recommend.py, with two homogeneous and four mixed combinations using existing scanned images. The stronger rule was added in response to mixed-batch risk. Both policies use identical per-page inference. All supported four-page groups in the single-script study had unanimous vote counts. Additional unsupported pages outside the sampled positions can escape detection. Continue to review the intended language manually.

The separate effect.py analysis projects the change if an operator accepted each suggestion in homogeneous four-page batches. Run it with the archived candidate and declared-profile summaries in the original script4 and bilingual4 folders. It uses group-mean scores for matched, previously measured language-specific and automatic profiles. The comparison excludes English in script4. Automatic script4 outputs used the earlier release candidate. Declared script4 outputs and both bilingual4 profiles used the final release. The hypothetical results in effect.json are conditional on operator acceptance. No complete new OCR run was performed by the advisory study. No inference branch has access to any reference language or any of these results.
