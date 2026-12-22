#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
new=${1:?usage: check-images.sh <new build dir> <out> <pose>=<accepted build dir>...}
out=${2:?out}
shift 2
rm -rf "$out" && mkdir -p "$out/shots"
still="still=1&atlas=1&freeze=1"
builds="new=$new"
pages=
poses=
for pair in "$@"; do
  pose=${pair%%=*}
  poses="$poses $pose"
  builds="$builds base_$pose=${pair#*=}"
  pages="$pages page@base_$pose:pose=$pose&$still page@new:pose=$pose&$still"
done
capture() {
  PRESENT_FLOOR_BUILDS="$builds" FAST_WASM_DIR="$new" PRESENT_FLOOR_PROBE=scripts/lib/image-probe.js PRESENT_FLOOR_SHOT_DIR="$out/shots" PRESENT_FLOOR_PAGES="$1" bash scripts/check-present-floor.sh HEAD "$out/$2" > /dev/null 2>&1
  cat "$out/$2/summary.txt" >> "$out/summary.txt"
}
capture "$pages" strict
python3 -I scripts/check-images.py "$out/shots" "$out/summary.txt" $poses
verdict=$?
if [ "$verdict" -eq 3 ]; then
  capture "page@new:pose=forest&$still&vegkinds=3 page@new:pose=forest&$still&vegkinds=6" masks
  python3 -I scripts/check-images.py "$out/shots" "$out/summary.txt" $poses
  verdict=$?
fi
exit "$verdict"
