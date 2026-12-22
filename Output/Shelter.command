#!/bin/zsh
here="${0:A:h}"
exec "$here/Hewn.app/Contents/MacOS/hewn" --resume "$here/Field/Shelter.hewn" --save-dir "$HOME/Library/Application Support/Hewn/Shelter" "$@"
