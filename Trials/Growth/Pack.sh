#!/bin/bash
# Run from the project root after the film and replay have been built.
set -euo pipefail
make package
kit=build/Growth/Hewn-Field-11
mkdir -p "$kit/Field"
ditto Output/Hewn.app "$kit/Hewn.app"
cp Output/Start.txt "$kit/"
cp Output/Field/{Growth.html,Growth.mp4,Growth.csv,Camp.hewnrecipes,Meadow.png,Amber.png,LowPine.png,Dusk.png} "$kit/Field/"
codesign --verify --deep --strict "$kit/Hewn.app"
ditto -c -k --keepParent "$kit" Output/Hewn-Field-11.zip
unzip -tq Output/Hewn-Field-11.zip
shasum -a 256 Output/Hewn.app.zip Output/Hewn-Field-11.zip Output/Field/Growth.mp4 > Trials/Growth/SHA256.txt
