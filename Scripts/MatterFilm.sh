#!/bin/bash
# Every sequence is a camera on an ordinary, seeded world.
set -eu
mkdir -p build Output/Field
names=(Fresh Knapping Facet Remnant Worn)
shots=(fresh knap scar struck worn)
frames=(44 166 104 52 64)
speeds=(60 60 120 60 60)
if [[ "$*" == *--full* ]]; then
  names+=(PickIntoWood Post Failure CutThrough Grounding)
  shots+=(pickwood post ruin cutaway landing)
  frames+=(136 86 185 352 185)
  speeds+=(60 120 60 60 60)
fi
if [[ "$*" != *--edit* ]]; then
  make all
  for i in "${!names[@]}"; do
    ./build/hewn --aa ultra --size 1280x720 --shot "${shots[i]}" --fps "${speeds[i]}" --frames "${frames[i]}" --raw build/film.bgra
    ffmpeg -v error -y -f rawvideo -pixel_format bgra -video_size 1280x720 -framerate 30 -i build/film.bgra -c:v libx264 -pix_fmt yuv420p -preset veryfast -crf 15 -movflags +faststart "build/${names[i]}.mp4"
  done
fi
xcrun clang++ -std=c++20 -fobjc-arc Scripts/Labels.mm -framework Cocoa -o build/labels
./build/labels
args=()
links=""
sequence=""
for i in "${!names[@]}"; do
  args+=(-i "build/${names[i]}.mp4" -i "build/matter$i.png")
  source="[$((2*i)):v]"
  if [[ "${names[i]}" == Grounding ]]; then
    # The second angle repeats the same free fall. Enter just before contact.
    links+="${source}trim=start_frame=85,setpts=PTS-STARTPTS[close];"
    source="[close]"
  fi
  links+="${source}[$((2*i+1)):v]overlay=0:H-h[v$i];"
  sequence+="[v$i]"
done
output=Output/Field/Flint.mp4
if [[ "$*" == *--full* ]]; then output=Output/Field/Contact.mp4; fi
ffmpeg -v error -y "${args[@]}" -filter_complex "$links${sequence}concat=n=${#names[@]}:v=1:a=0[out]" -map '[out]' -an -r 30 -c:v libx264 -crf 16 -preset veryfast -pix_fmt yuv420p -movflags +faststart "$output"
ffmpeg -v error -i "$output" -f null -
ffprobe -v error -show_entries stream=width,height,r_frame_rate,duration,nb_frames:format=size "$output"
