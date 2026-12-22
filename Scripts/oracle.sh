#!/bin/bash
# Build the reference C++ from the fork point without FMA contraction and record every test's stdout.
cd "$(git rev-parse --show-toplevel)"; set -u
rm -rf build/ref; mkdir -p build/ref/bin build/ref/out build/ref/prod
git archive 67dd062 Engine Tests Trials Shaders Output | tar -x -C build/ref
cd build/ref
F="-std=c++20 -O3 -w -IEngine -I. -mmacosx-version-min=14.0"
FW="-framework Cocoa -framework Metal -framework MetalKit -framework QuartzCore -framework CoreGraphics -framework CoreText"
one(){ src=$1; n=$(basename "${src%.*}"); ext=${src##*.}; O=""; [ $ext = mm ] && O="-fobjc-arc $FW"
 xcrun clang++ $F -ffp-contract=off $O $src -o bin/$n 2>out/$n.build || { echo "BUILD FAIL $src"; }; }
export -f one; export F FW
ls Tests/*.cpp Tests/Recipes.mm Trials/Contact/Time.cpp Trials/Performance/PhysicsReplay.mm | xargs -P4 -I{} bash -c 'one {}'
xcrun clang++ $F -ffp-contract=off -fobjc-arc Engine/main.mm $FW -o bin/hewn
xcrun clang++ $F $FW -fobjc-arc Trials/Performance/PhysicsReplay.mm -o prod/PhysicsReplay
xcrun clang++ $F Trials/Contact/Time.cpp -o prod/Time
for b in bin/*; do n=$(basename $b); case $n in hewn|DisplayMetal|MetalBed|ValleySeeds|Bench|ForestBench) continue;; esac
 $b > out/$n.txt 2> out/$n.err; echo "$n exit $?"; done
prod/PhysicsReplay > out/PhysicsReplay.prod.txt; prod/Time > out/Time.prod.txt
cmp out/PhysicsReplay.txt out/PhysicsReplay.prod.txt && echo contraction-neutral
