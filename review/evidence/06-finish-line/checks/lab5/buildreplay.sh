set -eu
cd "$WORK/lab5"
v=$1
mkdir -p "$v"
git -C ../librarian archive 10efe32 crates/librarian-core |tar -x -C "$v" --strip-components=2
if test "$v" = current;then cp -r ../librarian/crates/librarian-core/src/. "$v/src/"; fi
cd "$v"
D="$WORK/librarian/target/debug/deps"
opts=()
for lib in serde serde_json sha2 schemars thiserror pulldown_cmark blake3 regex;do
 opts+=(--extern "$lib=$(ls -t "$D"/lib$lib-*.rlib|head -1)")
done
export CARGO_MANIFEST_DIR="$PWD" CARGO_PKG_VERSION=0.1.0
cat src/lib.rs ../replay.rs > src/replay.rs
rustc src/replay.rs --edition=2024 --crate-name librarian_core -L dependency="$D" "${opts[@]}" -C codegen-units=12 -C opt-level=1 -o run
