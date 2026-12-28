#!/usr/bin/env bash
# Assemble the isolated experiments in a new detached worktree. No branch moves.
set -euo pipefail
umask 077
if [[ $# != 2 || "$2" != /* || -e "$2" || -L "$2" ]]; then
    echo "Usage: bash assemble.sh {root|kepler|combined|repair|inherit} /absolute/new/worktree" >&2
    exit 2
fi
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
base=d1bbdc9e8d392a05b7deed305ebca50c1103db3b
boundary=af6d684957f602e7c5b785a61fdf02457e6f7a5b
digits=86c6dbc604d91c1ab0f8fdbfa49d3094ef776b3c
fork=9c409af3a63f29a129da0734864b2077b097238e
case "$1" in
    root) tree=2558eb8c253881bd25d395011297d84ba8655b80 ;;
    kepler) tree=2e429f06b0b6f227d458729309f669940f9af2e3 ;;
    combined) tree=7e80d5bed9f6bd6a80d2c7914cbf35a50d4f7c0c ;;
    repair) tree=596cfb20beacb9d780a7d29ce9e9f8319daf6e4f ;;
    inherit) tree=048c91f509660d86c3811c6007930b66f9d55e26 ;;
    *) echo "Unknown build" >&2; exit 2 ;;
esac
patches=$(mktemp -d)
trap 'rm -f "$patches/root.diff" "$patches/kepler.diff"; rmdir "$patches"' EXIT
parts=()
if [[ "$1" != kepler ]]; then
    git -C "$repo" diff --no-ext-diff "$boundary^" "$boundary" -- crates > "$patches/root.diff"
    parts+=("$patches/root.diff")
fi
if [[ "$1" != root ]]; then
    git -C "$repo" diff --no-ext-diff "$fork" "$digits" -- crates > "$patches/kepler.diff"
    parts+=("$patches/kepler.diff")
fi
git -C "$repo" worktree add --detach "$2" "$base"
git -C "$2" apply --3way "${parts[@]}"
if [[ "$1" = repair || "$1" = inherit ]]; then
    git -C "$2" apply --index "$repo/tools/bench/record_review/font-boundary.patch"
fi
if [[ "$1" = inherit ]]; then
    git -C "$2" apply --index "$repo/tools/bench/record_review/font-winansi.patch"
fi
actual=$(git -C "$2" write-tree)
if [[ "$actual" != "$tree" ]]; then
    echo "Tree mismatch: $actual" >&2
    exit 1
fi
echo "$actual"
