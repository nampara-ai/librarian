set -eu
source env.sh
tag=$1; bin=$2; cpu=$3
export SCAN_TARGET="$WORK/$bin-opt" SCAN_LIBRARY="$WORK/optical-lab"
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 MKL_NUM_THREADS=1
out="$WORK/fresh-table/$tag"
mkdir "$out"
ln -s "$WORK/librarian" "$out/librarian"
mkdir "$out/fresh-table"
cd "$out/fresh-table"
cp "$WORK/fresh-table/"{fields.py,prepare.py,verify.py,protocol.txt,lock.json,manifest.json,paddle-wrapper.sh} .
for name in bare searchable truth.json baseline;do ln -s "$WORK/fresh-table/$name" "$name";done
sed -i 's/^exec "\$SCAN_TARGET"/PATH="$WORK\/missing-ts" exec "$SCAN_TARGET"/' paddle-wrapper.sh
chmod +x paddle-wrapper.sh
sha256sum "$SCAN_TARGET" paddle-wrapper.sh lock.json | awk '{print $1}' > "$out/digests.txt"
(cd "$SCAN_LIBRARY/engines"; find . -type f -print0 | sort -z | xargs -0 -r sha256sum) > "$out/engines.sha256"
taskset -c "$cpu" python verify.py candidate ./paddle-wrapper.sh
sha256sum "$SCAN_TARGET" paddle-wrapper.sh lock.json | awk '{print $1}' | cmp - "$out/digests.txt"
(cd "$SCAN_LIBRARY/engines"; sha256sum -c --quiet "$out/engines.sha256")
