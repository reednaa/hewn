#!/bin/sh
set -eu

# Run from the active source root. Without a reference, build only the
# current renderer and its upload and culling checks. To compare, pass a
# second source root containing Engine/ and Shaders/. The renderer, HUD,
# buffers and shaders come from that folder. Both runs use the active
# simulation, camera, terrain generator and action logic.
if [ "$#" -gt 1 ]; then
    echo "usage: sh $0 [reference-source-directory]" >&2
    exit 2
fi
mkdir -p build
if [ "$#" -eq 1 ]; then
    ref=build/render-reference
    mkdir -p "$ref/Engine" "$ref/Shaders"
    headers="Renderer Visibility DebrisCulling FrameUpload Ink PanelArt HUD"
    for name in ValleyDraw Reflection; do
        if [ -f "$1/Engine/$name.hpp" ]; then headers="$headers $name"; fi
    done
    echo "Copying $headers and Metal shaders from $1" >&2
    for name in $headers; do
        cp "$1/Engine/$name.hpp" "$ref/Engine/"
    done
    cp "$1"/Shaders/*.metal "$ref/Shaders/"
fi

compile_trial() {
    xcrun clang++ -std=c++20 -O3 -fobjc-arc -mmacosx-version-min=14 -IEngine -Ibuild "-DRENDER_REFERENCE=${3:-0}" \
        -Wall -Wextra -Wno-missing-field-initializers "Trials/Performance/$1.mm" \
        -framework Cocoa -framework Metal -framework MetalKit -framework QuartzCore \
        -framework CoreGraphics -framework CoreText -o "build/$2"
}
compile_trial FrameUpload frame-upload
compile_trial DebrisCulling debris-culling
compile_trial FrameRate frame-rate
if [ "$#" -eq 1 ]; then
    compile_trial RenderPair render-pair
    compile_trial FrameRate frame-rate-base 1
else
    echo "For paired trials, run sh $0 /path/to/reference-source" >&2
fi
