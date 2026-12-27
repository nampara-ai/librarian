KNOWN-LANGUAGE INBOX

For image-only files with a known language, test this wrapper on a separate output folder. It creates a temporary workspace, uses the configured Tesseract language pack, keeps the normal selective page routing, and removes the temporary workspace when the command exits. It leaves current preferences untouched. A readable native text layer can prevent an OCR pass. The wrapper works at batch level. Use one language per command.

Requirements include Bash, the built Librarian CLI, PDFium and a local Tesseract installation. If you keep the packs outside Tesseract's normal location, export TESSDATA_PREFIX to the directory containing the .traineddata files, including the standard configs directory. Confirm the exact language code with tesseract --list-langs. Select a new output directory outside the source directory. Run the command from the directory containing read-batch.sh.

export LIBRARIAN_BIN=/path/to/librarian
export PDFIUM=/path/to/libpdfium.so
bash read-batch.sh ben /path/to/bengali-scans /path/to/bengali-results
bash read-batch.sh sin /path/to/sinhala-scans /path/to/sinhala-results

For mixed scripts see --ocr=multilingual in START-HERE.txt. Compare a sample with the original images. This is a separate CLI helper, supplied outside the application. Language pack accuracy varies substantially. The study also found examples where an explicit pack lowered accuracy. See checks/bilingual4/ and checks/script4/ for the paired checks and study limitations.
