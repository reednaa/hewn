#!/bin/sh
set -eu

# Build the renderer with its upload and culling checks. To compare with an
# older renderer, pass a second source root of the Rust engine. Its frame-rate
# program is built from its own sources as build/frame-rate-base.
if [ "$#" -gt 1 ]; then
    echo "usage: sh $0 [reference-source-directory]" >&2
    exit 2
fi
make build/frame-upload build/debris-culling build/frame-rate build/render-pair
if [ "$#" -eq 1 ]; then
    cargo build --release --manifest-path "$1/Cargo.toml" --example frame_rate --target-dir build/render-reference
    cp build/render-reference/release/examples/frame_rate build/frame-rate-base
fi
