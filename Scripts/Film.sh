#!/bin/bash
# Rebuild the current full contact study from the repository root.
set -eu
exec bash Scripts/MatterFilm.sh --full "$@"
