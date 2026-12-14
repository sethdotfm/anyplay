#!/bin/sh
# Generates spike/media/{test.mov,audio16.mov,audio32.mov}. Needs ffmpeg and python3 on PATH.
set -e
cd "$(dirname "$0")" && mkdir -p media && cd media
ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc2=size=1280x720:rate=30:duration=10 \
  -f lavfi -i sine=frequency=440:sample_rate=48000:duration=10 \
  -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest test.mov
# sine has fixed amplitude 0.125 (-18.0618 dBFS); volume lifts it to -(n+2) dBFS. Track 7 silent, track 2 at 1.5 (clips to 0 dBFS).
gen() {
  N=$1; D=$2; OUT=$3; set --; MAPS=""
  for n in $(seq 1 "$N"); do
    if [ "$N" = 16 ]; then
      case $n in
        7) g=-200 ;;
        2) g=$(python3 -c "import math;print(round(20*math.log10(1.5/0.125),4))") ;;
        *) g=$(python3 -c "print(round(-($n+2)+18.0618,4))") ;;
      esac
    else g=0; fi
    set -- "$@" -f lavfi -i "sine=frequency=1000:sample_rate=48000:duration=$D,volume=${g}dB"
    MAPS="$MAPS -map $((n-1)):a"
  done
  ffmpeg -hide_banner -loglevel error -y "$@" $MAPS -c:a pcm_s24le -t "$D" "$OUT"
}
gen 16 10 audio16.mov
gen 32 5 audio32.mov
