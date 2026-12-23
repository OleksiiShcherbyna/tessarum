#!/bin/sh
# Puts a screenshot on the README's background: rounded corners, a soft shadow, a blue to violet
# gradient. Usage: frame.sh in.png out.png   (needs ImageMagick)
set -eu
in=$1 out=$2
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
w=$(identify -format %w "$in")
h=$(identify -format %h "$in")
# Proportional to the picture, so that small cards and whole windows look alike.
short=$((w < h ? w : h))
pad=$((short / 10)); [ "$pad" -lt 40 ] && pad=40
r=$((short / 45)); [ "$r" -lt 12 ] && r=12
W=$((w + 2 * pad)) H=$((h + 2 * pad))
convert -size "${w}x${h}" xc:none -fill white -draw "roundrectangle 0,0,$((w - 1)),$((h - 1)),$r,$r" "$tmp/mask.png"
convert "$in" -alpha set "$tmp/mask.png" -compose DstIn -composite "$tmp/card.png"
convert "$tmp/card.png" \( +clone -background black -shadow 55x$((pad / 4))+0+$((pad / 6)) \) +swap \
  -background none -layers merge +repage "$tmp/shadowed.png"
convert -size "${W}x${H}" -define gradient:angle=135 gradient:'#2b4a8f-#3b1f5e' "$tmp/back.png"
convert "$tmp/back.png" "$tmp/shadowed.png" -gravity center -compose over -composite -depth 8 -strip "$out"
