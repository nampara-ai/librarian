set -eu
source env.sh
while ! grep -q 'status' lab6/time-off.json 2>/dev/null;do sleep 3;done
export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1
taskset -c 0-3 python lab6/verify.py pb >lab6/pb.log 2>&1 & pb=$!
taskset -c 4-7 python lab6/verify.py dp fresh >lab6/external.log 2>&1 & ext=$!
taskset -c 8 bash lab6/cli.sh >lab6/integration.log 2>&1
taskset -c 8 python verify_projection.py sprint-opt >lab6/projection.log 2>&1
taskset -c 8 python -B number5/complete/omissions_smoke.py --binary sprint-opt --library optical-lab --pdfium "$PDFIUM" --output lab6/smoke.json >lab6/smoke.log 2>&1
taskset -c 8 python librarian/tools/bench/sweep.py --librarian "$WORK/sprint-opt" --pdfium "$PDFIUM" --jobs 1 sweep >lab6/sweep.log 2>&1 &
sweep=$!
wait $ext
taskset -c 4,5 python lab6/packtest.py >lab6/packtest.log 2>&1 & one=$!
taskset -c 6,7 python lab6/packtest36.py >lab6/packtest36.log 2>&1 & two=$!
wait $pb
wait $one
wait $two
wait $sweep
echo 'Final functional checks complete'
