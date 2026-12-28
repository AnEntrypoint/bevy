# Vendored web dependencies

Committed copies of the browser modules the game page imports. Refresh with `scripts/vendor-web-deps.sh`.

- brotli-dec: brotli-dec-wasm 2.3.2 (MIT or Apache-2.0) pkg/brotli_dec_wasm.js, its wasm and both licences from the npm tarball, copied to web/vendor/brotli-dec. The planet page decodes its engine and tree pack with it, because Chromium's DecompressionStream has no brotli
- wireweave src: AnEntrypoint/wireweave commit f7003d863bdb90639264d2346216b52281f35144 (package 0.3.64), copied to web/vendor/wireweave/src
- nostr-tools: 2.25.2 lib/nostr.bundle.js from the wireweave install, copied to web/vendor/nostr-tools
- xstate: 5.33.4 dist from the npm tarball, copied to web/vendor/xstate/dist
- gltf: the decoders three.js ships in examples/jsm/libs, copied by hand to web/vendor/gltf: meshoptimizer 1.1 (MIT), Draco (Apache-2.0) and the Basis Universal transcoder (Apache-2.0). `draco.mjs` and `basis.mjs` are the shipped scripts with one `export default` line added; a page loads each only when a model needs it
- sqlite: SQLite as sql.js 1.13.0 builds it (MIT, SQLite itself is in the public domain), sql-wasm.js and sql-wasm.wasm from its npm package, copied by hand to web/vendor/sqlite. `sql.mjs` is the shipped script with a `let module;` line before it and an `export default` line after it; a page loads it only when a job of its game asks for sql
- three: 0.185.1 build/three.webgpu.min.js, build/three.core.min.js and LICENSE of the npm package (MIT), copied by hand to web/vendor/three. The Spawn 6 runtime takes geometry, matrices and the TSL shader compiler from it; it never makes a renderer or a device
