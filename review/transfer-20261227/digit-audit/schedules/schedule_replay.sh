#!/bin/sh
# Run inside a prepared Kepler scratch folder. E points to review/transfer-20261227.
# Pass absolute paths to the two replay.rs example binaries built from each revision.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
before=$1
after=$2
for rev in 2ea807b af6d684; do
    exe=$before
    if [ "$rev" = af6d684 ]; then exe=$after; fi
    mkdir "out/$rev"
    for group in paired finance papers court official fontblind fontbench \
                 slicecourt slicefinance sliceofficial slicepapers fontsprobe realocr \
                 altslicecourt altslicefinance altsliceofficial altslicepapers \
                 altrastercourt altrasterofficial altrasterpapers; do
        case "$group" in
            alt*) input=894abf5-layout ;;
            slice*) input=894abf5-standard ;;
            fontsprobe) input=fixed-standard ;;
            realocr) input=bounded-standard ;;
            *) input=bounded-fast ;;
        esac
        "$exe" "out/$rev/$group" "out/$input/${group#alt}/"*.layout.json
    done
done
python3 -B "$here/summarize.py" "$E" out > schedule-diff.json
