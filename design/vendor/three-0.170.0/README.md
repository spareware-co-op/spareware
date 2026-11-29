# three 0.170.0 (the 3D drawing library)

Vendored so no page loads it from an outside website: the server and the published demos serve these files themselves.

- Source: the npm registry package `three@0.170.0` (https://www.npmjs.com/package/three).
- Registry sha512 of the package file (`three-0.170.0.tgz`): `sha512-FQK+LEpYc0fBD+J8g6oSEyyNzjp+Q7Ks1C568WWaoMRLW+TkNNWmenWeGgJjV105Gd+p/2ql1ZcjYvNiPZBhuQ==`. The package was checked against it before it was unpacked.
- Licence: MIT (`LICENSE`, copied unchanged).
- Copied, unchanged, only what the pages use: `build/three.module.min.js` and `examples/jsm/controls/OrbitControls.js` (which imports only `three`). The pages map the bare name `three` to the first and `three/addons/` to `examples/jsm/` in their import maps.
- `SHA256SUMS` holds the sha256 of every copied file; the server's `tests/hosting.rs` checks it, so a changed file fails the build.
- To change the version: unpack the new package, check its registry sha512, replace the folder (new folder name), update every import map, and regenerate `SHA256SUMS`.
