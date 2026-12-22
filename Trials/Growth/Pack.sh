#!/bin/bash
# Run from the project root after the film and replay have been built.
set -euo pipefail
make app
kit=build/Growth/Subw-Field-11
mkdir -p "$kit/Field"
ditto Output/Subw.app "$kit/Subw.app"
cp Output/Start.txt "$kit/"
cp Output/Field/{Growth.html,Growth.mp4,Growth.csv,Camp.subwrecipes,Meadow.png,Amber.png,LowPine.png,Dusk.png} "$kit/Field/"
codesign --verify --deep --strict "$kit/Subw.app"
ditto -c -k --keepParent "$kit" Output/Subw-Field-11.zip
unzip -tq Output/Subw-Field-11.zip
