#!/bin/sh
set -eu
mkdir -p build Output/Field
if [ "${1:-}" != "--map-only" ]; then
    xcrun clang++ -std=c++20 -O3 -IEngine Trials/Contact/Measure.cpp -o build/contact-map
    ./build/contact-map > build/soil.json
fi
node -e 'const fs=require("fs"),d=require("./build/soil.json"); if(d.frames.some(f=>f.below)) throw Error("Attached leaf below support");fs.writeFileSync("Output/Field/Ground.html",fs.readFileSync("Trials/Contact/Map.html","utf8").replace("DATA_HERE",JSON.stringify(d)))'
