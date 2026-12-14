#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tag=${RTS_ASSETS_TAG:-rts-assets-1}
repo=${RTS_ASSETS_REPO:-AnEntrypoint/bevy}
dest=web/wasm-rts/assets
ref=target/rts-reference
if [ -f "$dest/rts/models/abaddon-skinned.glb" ] && [ -f "$ref/bandA1-tick0064.png" ]; then echo ASSETS_CACHED; exit 0; fi
work=$(mktemp -d)
gh release download "$tag" --repo "$repo" --pattern rts-assets.tar.zst --dir "$work"
gh release download "$tag" --repo "$repo" --pattern oscraft-bandA1-tick0064.png --dir "$work"
mkdir -p "$dest" "$ref"
zstd -dc "$work/rts-assets.tar.zst" | tar -xf - -C "$dest"
mv "$work/oscraft-bandA1-tick0064.png" "$ref/bandA1-tick0064.png"
rm -rf "$work"
echo ASSETS_FETCHED $(find "$dest/rts" -type f | wc -l) files
