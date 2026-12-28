#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
wireweave=${WIREWEAVE_DIR:-/workspace/wireweave}
xstate_version=5.33.4
out=web/vendor
rm -rf "$out"
mkdir -p "$out/wireweave" "$out/nostr-tools" "$out/xstate"
cp -r "$wireweave/src" "$out/wireweave/src"
cp "$wireweave/node_modules/nostr-tools/lib/nostr.bundle.js" "$out/nostr-tools/nostr.bundle.js"
if [ ! -f target/vendor/xstate/dist/xstate.esm.js ]; then
  mkdir -p target/vendor
  (cd target/vendor && npm pack "xstate@$xstate_version" > /dev/null && mkdir -p xstate && tar -xzf "xstate-$xstate_version.tgz" -C xstate --strip-components=1)
fi
cp -r target/vendor/xstate/dist "$out/xstate/dist"
mkdir -p target/vendor/brotli-dec
(cd target/vendor && npm pack brotli-dec-wasm@2.3.2 > /dev/null && tar -xzf brotli-dec-wasm-2.3.2.tgz -C brotli-dec --strip-components=1)
mkdir -p "$out/brotli-dec"
cp target/vendor/brotli-dec/pkg/brotli_dec_wasm.js target/vendor/brotli-dec/pkg/brotli_dec_wasm_bg.wasm target/vendor/brotli-dec/LICENSE-MIT.txt target/vendor/brotli-dec/LICENSE-Apache.txt "$out/brotli-dec/"
echo VENDOR_DONE
