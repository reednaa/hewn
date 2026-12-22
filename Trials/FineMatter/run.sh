#!/bin/bash
# Rebuild both layouts in private directories regardless of which one
# currently ships in Engine. The benchmark never edits the live headers.
set -euo pipefail
trial="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$trial"/../.. && pwd)"
mkdir -p "$root/build"
lab="$(mktemp -d "$root/build/fine-matter.XXXXXX")"
echo "Results in $lab"
for kind in dense sparse; do
    dst="$lab/$kind"
    mkdir -p "$dst"
    cp -R "$root/Engine" "$root/Tests" "$dst/"
    if grep -q 'struct WoodField' "$dst/Engine/WoodGrid.hpp"; then
        if [[ "$kind" = dense ]]; then
            (cd "$dst" && patch -f -s -R -p1 < "$trial/Fine.patch")
        fi
    elif [[ "$kind" = sparse ]]; then
        (cd "$dst" && patch -f -s -p1 < "$trial/Fine.patch")
    fi
    if ! grep -q 'struct Grid : WoodGrid' "$dst/Engine/StoneDamage.hpp"; then
        (cd "$dst" && patch -f -s -p1 < "$trial/Cliff.patch")
    fi
    cp -R "$dst/Engine" "$dst/probes"
    # Switch pitch between independent trials in a single compiled binary.
    sed -i '' 's/float pitch=.010f;/float pitch=finePitch;/' "$dst/probes/WoodGrid.hpp"
    sed -i '' 's/inline constexpr float pitch=/inline float pitch=/' "$dst/probes/StoneDamage.hpp"
    xcrun clang++ -std=c++20 -O3 -I"$dst/probes" "$trial/Bench.cpp" -o "$dst/bench"
    "$dst/bench" "${REPEATS:-5}" > "$lab/$kind.csv"
done
if [[ "${1:-}" = extra || "${1:-}" = full ]]; then
    "$lab/sparse/bench" "${REPEATS:-5}" extra > "$lab/extra.csv"
fi
python3 "$trial/report.py" "$lab"
xcrun clang++ -std=c++20 -O3 -I"$lab/sparse/Engine" "$trial/Verify.cpp" -o "$lab/verify"
"$lab/verify"
if [[ "${1:-}" = full ]]; then
    cd "$lab/sparse"
    failed=0
    for test in Coverage Cliff; do
        echo "Running $test"
        if ! xcrun clang++ -std=c++20 -O3 -IEngine "$trial/$test.cpp" -o "$test" || ! "./$test"; then
            echo "FAILED $test"
            failed=1
        fi
    done
    for test in Kerf Field TimberPath Archive Forest Landing Ruin StoneDamage EdgeWear; do
        echo "Running $test"
        if ! xcrun clang++ -std=c++20 -O3 -IEngine "Tests/$test.cpp" -o "$test" || ! "./$test"; then
            echo "FAILED $test"
            failed=1
        fi
    done
    exit "$failed"
fi
