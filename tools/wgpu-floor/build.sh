#!/usr/bin/env bash
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out=${1:?usage: tools/wgpu-floor/build.sh <out-dir>}
cd "$root/tools/wgpu-floor"
CARGO_TARGET_DIR="$root/target/wgpu-floor" cargo build --release --target wasm32-unknown-unknown --offline
mkdir -p "$out"
"$root/target/tools-wasm/bin/wasm-bindgen" --target web --out-dir "$out" --out-name wgpu_floor "$root/target/wgpu-floor/wasm32-unknown-unknown/release/wgpu_floor.wasm"
cp index.html "$out/index.html"
touch "$out/.complete"
