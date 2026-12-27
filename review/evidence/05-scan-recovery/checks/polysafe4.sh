set -eu
source env.sh
export OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1
until [ -f a4complete ] && [ "$(awk '/^MemAvailable:/{print $2}' /proc/meminfo)" -gt 3980000 ]; do sleep 6; done
taskset -c 0-3 python pbrun.py polyfinal safe poly mix4 > polyfinal.log 2>&1
touch polyfinalcomplete
