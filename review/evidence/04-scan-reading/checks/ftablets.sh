set -eu
source env.sh
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 MKL_NUM_THREADS=1
out="$WORK/fresh-table/tsraw"
mkdir "$out";ln -s "$WORK/librarian" "$out/librarian"; mkdir "$out/fresh-table";cd "$out/fresh-table"
cp "$WORK/fresh-table/"{fields.py,prepare.py,verify.py,protocol.txt,lock.json,manifest.json,paddle-wrapper.sh} .
for name in bare searchable truth.json baseline;do ln -s "$WORK/fresh-table/$name" "$name";done
taskset -c 8 python verify.py candidate "$WORK/raw-opt"
