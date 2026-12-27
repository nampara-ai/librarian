set -eu
d="$WORK/shared/release/deps"
echo 'use librarian_core::layout;' >lab5/race/run.rs
cat lab5/replay.rs >>lab5/race/run.rs
for lib in "$d"/libserde-*.rlib;do
 if rustc --edition 2024 -C opt-level=2 -L "dependency=$d" --extern librarian_core=$(ls -t "$d"/liblibrarian_core-*.rlib|head -1) --extern serde="$lib" --extern serde_json=$(ls -t "$d"/libserde_json-*.rlib|head -1) lab5/race/run.rs -o lab5/race/run;then exit 0;fi
done
exit 1
