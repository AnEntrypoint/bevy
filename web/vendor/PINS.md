# Vendored web dependencies

Committed copies of the browser modules the game page imports. Refresh with `scripts/vendor-web-deps.sh`.

- wireweave src: AnEntrypoint/wireweave commit e4cf2466045bcee1a08ea53b6393543bf17ecadb (package 0.3.64), copied to web/vendor/wireweave/src
- nostr-tools: 2.25.2 lib/nostr.bundle.js from the wireweave install, copied to web/vendor/nostr-tools
- xstate: 5.33.4 dist from the npm tarball, copied to web/vendor/xstate/dist
- gltf: the decoders three.js ships in examples/jsm/libs, copied by hand to web/vendor/gltf: meshoptimizer 1.1 (MIT), Draco (Apache-2.0) and the Basis Universal transcoder (Apache-2.0). `draco.mjs` and `basis.mjs` are the shipped scripts with one `export default` line added; a page loads each only when a model needs it
