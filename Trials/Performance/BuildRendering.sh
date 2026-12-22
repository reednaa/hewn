#!/bin/sh
set -eu

# Run from the source root. A separate directory keeps the reference
# visibility code and Metal library independent from the active renderer.
ref=build/render-reference
mkdir -p "$ref/Engine" "$ref/Shaders"
if [ "$#" -eq 1 ]; then
    cp "$1/Engine/Renderer.hpp" "$1/Engine/Visibility.hpp" "$ref/Engine/"
    cp "$1"/Shaders/*.metal "$ref/Shaders/"
elif [ "$#" -eq 0 ]; then
    # Reverse just the rendering work in a scratch copy. Keep any concurrent
    # display configuration and resolve changes identical between renderers.
    git show c11c678:Engine/Renderer.hpp > "$ref/before.hpp"
    git show 8b8efc0:Engine/Renderer.hpp > "$ref/after.hpp"
    git merge-file -p Engine/Renderer.hpp "$ref/after.hpp" "$ref/before.hpp" > "$ref/Engine/Renderer.hpp"
    git show c11c678:Engine/Visibility.hpp > "$ref/Engine/Visibility.hpp"
    cp Shaders/*.metal "$ref/Shaders/"
    git show c11c678:Shaders/World.metal > "$ref/Shaders/World.metal"
else
    echo "usage: sh $0 [reference-source-directory]" >&2
    exit 2
fi

compile_trial() {
    xcrun clang++ -std=c++20 -O3 -fobjc-arc -mmacosx-version-min=14 -IEngine -Ibuild \
        -Wall -Wextra -Wno-missing-field-initializers "Trials/Performance/$1.mm" \
        -framework Cocoa -framework Metal -framework MetalKit -framework QuartzCore \
        -framework CoreGraphics -framework CoreText -o "build/$2"
}
compile_trial FrameUpload frame-upload
compile_trial DebrisCulling debris-culling
compile_trial RenderPair render-pair
