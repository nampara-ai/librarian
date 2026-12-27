set -eu
source env.sh
while ! grep -q '^ready' lab6/sprint.log;do
  if grep -q '^error' lab6/sprint.log;then exit 1;fi
  sleep 3
done
export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1
py=$(which python)
for mode in selective off;do
  n=8; if [ "$mode" = off ];then n=20;fi
  date -u
  taskset -c 0-3 env PATH="$WORK/missing-ts" "$py" lab6/compare-speed.py "$WORK/safe-opt" "$WORK/sprint-opt" "$WORK/od/pdfs" "$WORK/optical-lab" "$PDFIUM" --jobs 4 --pairs "$n" --ocr "$mode" >"lab6/$mode.json"
  python deliver5/checks/time-review.py "lab6/$mode.json" >"lab6/time-$mode.json" || grep -q 'status' "lab6/time-$mode.json"
  cat "lab6/time-$mode.json"
done
date -u
