set -eu
deps="$WORK/librarian/target/debug/deps"
export CARGO_BIN_EXE_librarian="$WORK/safe-opt"
rustc --test --edition=2024 -L "dependency=$deps" --extern serde_json="$(ls -t "$deps"/libserde_json-*.rlib|head -1)" --extern tempfile="$(ls -t "$deps"/libtempfile-*.rlib|head -1)" librarian/crates/librarian-cli/tests/parse.rs -o "$WORK/release-integration"
"$WORK/release-integration"
