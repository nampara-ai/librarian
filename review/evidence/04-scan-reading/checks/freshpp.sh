set -eu
source env.sh
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 MKL_NUM_THREADS=1
p=$1; bin=$2; cpus=$3; jobs=$4
mkdir -p missing-ts
[ -x missing-ts/bash ] || ln -s /bin/bash missing-ts/bash
python fresh-text/withlibrary.py --library "$WORK/optical-lab" --binary "./$bin-opt" --out "fresh-text/$p-run"
PY=$(command -v python)
taskset -c "$cpus" env PATH="$WORK/missing-ts" "$PY" fresh-text/scorefresh.py "$p" "fresh-text/$p-run" --selective --control baseline --jobs "$jobs"
