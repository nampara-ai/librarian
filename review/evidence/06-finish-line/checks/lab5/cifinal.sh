set -eu
source env.sh
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1
cd librarian
cargo fmt --all --check
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence > ../finish5tests.log 2>&1
cargo clippy --workspace --all-targets --locked -- -D warnings > ../finish5clippy.log 2>&1
echo passed
