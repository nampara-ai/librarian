set -eu
D=$WORK/shared/release/deps
opts=()
for lib in serde serde_json sha2 schemars thiserror pulldown_cmark blake3 regex;do
 opts+=(--extern "$lib=$(ls -t "$D"/lib$lib-*.rlib|head -1)")
done
export CARGO_PKG_VERSION=0.1.0
for name in before after;do
 path=$WORK/lab5/previous; if [ "$name" = after ];then path=$WORK/librarian/crates/librarian-core;fi
 export CARGO_MANIFEST_DIR=$path
 rustc "$path/src/lib.rs" --edition=2024 --crate-type rlib --crate-name "$name" -L dependency="$D" "${opts[@]}" -C opt-level=2 -C codegen-units=12 -C debug-assertions=no -o "lab5/lib$name.rlib"
done
