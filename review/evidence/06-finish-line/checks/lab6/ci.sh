set -eu
source env.sh
export CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1
cd librarian
cargo fmt --all --check
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence > ../lab6/sprinttests.log 2>&1
cargo clippy --workspace --all-targets --locked -- -D warnings > ../lab6/sprintclippy.log 2>&1
echo passed
