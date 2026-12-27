set -eu
source env.sh
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 OMP_THREAD_LIMIT=1 MKL_NUM_THREADS=1
# Same 200 PDFs in the same order. Stage both binaries, dependencies and
# inputs on tmpfs to isolate CPU processing on subsecond jobs.
dir=$(mktemp -d /tmp/librarian-read.XXXXXXXX)
trap 'rm -rf -- "$dir"' EXIT
cp safe-opt sprint-opt "$dir"
cp "$PDFIUM" "$dir/"
cp -R od/pdfs "$dir/"
py=$(which python)
date -u
taskset -c 0-3 env PATH="$WORK/missing-ts" "$py" lab6/compare-speed.py "$dir/safe-opt" "$dir/sprint-opt" "$dir/pdfs" "$WORK/optical-lab" "$dir/$(basename "$PDFIUM")" --jobs 4 --pairs 48 --ocr off >lab6/resident.json
python deliver5/checks/time-review.py lab6/resident.json >lab6/time-resident.json || grep -q status lab6/time-resident.json
cat lab6/time-resident.json
