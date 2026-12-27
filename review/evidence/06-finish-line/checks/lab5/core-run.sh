set -eu
until [ -f lab5/libafter.rlib ];do if grep -q '^error' lab5/compile-pair.log;then exit 1;fi;sleep 2;done
d=$WORK/shared/release/deps
rustc --edition=2024 -C opt-level=2 -L "dependency=$d" --extern before=lab5/libbefore.rlib --extern after=lab5/libafter.rlib --extern serde_json=lab5/libjson_pair.rlib --extern libc=$(ls -t "$d"/liblibc-*.rlib|head -1) lab5/core-time.rs -o lab5/cores
taskset -c 7 lab5/cores bench-safe/paddle/md >lab5/core-mixed.txt
taskset -c 7 lab5/cores runs/recoverfastdev/text/md >lab5/core-native.txt
