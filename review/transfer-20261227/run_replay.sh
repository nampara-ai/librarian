#!/bin/sh
# Usage: sh run_replay.sh CHECKOUT WORK 24a91c8 e706772 240a0e8 894abf5
set -eu
here=$(cd "$(dirname "$0")" && pwd)
src=$(cd "$1" && pwd)
work=$(cd "$2" && pwd)
shift 2
cd "$work"
mkdir -p results
for rev in "$@"; do
    dir="$work/replay-$rev"
    mkdir "$dir"
    git -C "$src" archive "$rev" | tar -x -C "$dir"
    mkdir -p "$dir/crates/librarian-core/examples"
    cp "$here/replay.rs" "$dir/crates/librarian-core/examples/transfer_replay.rs"
    groups="slicecourt sliceofficial slicefinance slicepapers paired"
    case "$rev" in
        24a91c8|e706772) groups="$groups court official finance" ;;
    esac
    if [ -d "$work/out/894abf5-fast/papers" ]; then groups="$groups papers"; fi
    for group in $groups; do
        if [ "$group" = slicepapers ] && [ ! -d "$work/out/894abf5-fast/$group" ]; then continue; fi
        dst="$work/out/$rev-replay/$group"
        cargo run --manifest-path "$dir/Cargo.toml" --locked --release -p librarian-core --example transfer_replay -- "$dst" "$work/out/894abf5-fast/$group/"*.layout.json
        printf '{}\n' > "$dst/receipt.json"
    done
    python3 "$here/score.py" "$rev-replay"
    python3 "$here/paired/ledger_pilot.py" score paired/corpus "out/$rev-replay/paired" --versus out/24a91c8-replay/paired > "results/$rev-replay.json"
done
