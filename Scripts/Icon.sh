#!/bin/sh
# Refresh the checked-in icon after editing the vector source.
set -eu
dir=build/Hewn.iconset
mkdir -p "$dir"
for n in 16 32 128 256 512; do
    rsvg-convert -w "$n" -h "$n" Scripts/Hewn.svg -o "$dir/icon_${n}x${n}.png"
    rsvg-convert -w "$((2*n))" -h "$((2*n))" Scripts/Hewn.svg -o "$dir/icon_${n}x${n}@2x.png"
done
# ICNS stores each standard and Retina PNG under its own four-byte type.
node <<'END'
const fs = require('node:fs')
const elements = []
function chunk(name, body) {
  const header = Buffer.alloc(8)
  header.write(name)
  header.writeUInt32BE(8 + body.length, 4)
  return Buffer.concat([header, body])
}
for (const [size, regular, retina] of [[16,'icp4','ic11'],[32,'icp5','ic12'],[128,'ic07','ic13'],[256,'ic08','ic14'],[512,'ic09','ic10']]) {
  const image = 'build/Hewn.iconset/icon_' + size + 'x' + size
  elements.push(chunk(regular, fs.readFileSync(image + '.png')))
  elements.push(chunk(retina, fs.readFileSync(image + '@2x.png')))
}
fs.writeFileSync('Engine/Hewn.icns', chunk('icns', Buffer.concat(elements)))
END
