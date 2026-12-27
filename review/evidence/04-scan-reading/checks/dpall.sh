set -eu
source env.sh
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 MKL_NUM_THREADS=1
p=$1; b=$2
mkdir -p "bench-$p"
src="$WORK/bench-$p"
for args in 'paddle optical-lab' 'tesseract tst'; do
 read -r tag lib <<< "$args"
 if [ "$lib" = tst ]; then lib="bench-$p/tst"; fi
 options=()
 if [ "$tag" = paddle ]; then options+=(env PATH="$WORK/missing-ts"); fi
 "${options[@]}" "$WORK/$b-opt" --library "$WORK/$lib" parse "$WORK/od/pdfs" --plain --furniture --words --jobs 4 --ocr=selective --create-output --pdfium "$PDFIUM" -o "$src/$tag/md" --json >"$src/$tag.jsonl"
done
python librarian/tools/bench/benchmark.py --librarian "$WORK/$b-opt" --pdfium "$PDFIUM" --bench "$WORK/od" --compare "paddle=$src/paddle/md" --compare "tesseract=$src/tesseract/md" --out "$WORK/od-$p"
