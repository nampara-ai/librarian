set -eu
d=$WORK/shared/release/deps
j=$(echo "$CARGO_HOME"/registry/src/*/serde_json-1.0.154)
opts=()
for lib in itoa memchr zmij serde_core;do opts+=(--extern "$lib=$(ls -t "$d"/lib$lib-*.rlib |head -1)");done
rustc --edition=2021 --cfg 'fast_arithmetic="64"' --crate-type=rlib --crate-name=json_pair -L dependency="$d" "${opts[@]}" --cfg 'feature="std"' --cfg 'feature="alloc"' -C opt-level=1 "$j/src/lib.rs" -o lab5/libjson_pair.rlib
