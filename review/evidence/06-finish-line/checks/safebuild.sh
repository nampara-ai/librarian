set -eu
source env.sh
cd librarian
CARGO_TARGET_DIR="$WORK/shared" CARGO_BUILD_JOBS=2 cargo build --locked --release -p librarian-cli --bin librarian
cp ../shared/release/librarian "../$1-opt"
echo ready
