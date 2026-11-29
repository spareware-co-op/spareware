# leaflet 1.9.4 (the map library)

Vendored so no page loads it from an outside website: the server and the published demos serve these files themselves. The map tiles and map data the Transport demo draws still come from their own services (the demo's data, listed in `tests/hosting.rs` and in the demo's "About the data" box).

- Source: the npm registry package `leaflet@1.9.4` (https://www.npmjs.com/package/leaflet).
- Registry sha512 of the package file (`leaflet-1.9.4.tgz`): `sha512-nxS1ynzJOmOlHp+iL3FyWqK89GtNL8U8rvlMOsQdTTssxZwCXh8N2NB3GDQOL+YR3XnWyZAxwQixURb+FA74PA==`. The package was checked against it before it was unpacked.
- Licence: BSD-2-Clause (`LICENSE`, copied unchanged).
- Copied, unchanged, from the package's `dist/`: `leaflet.js`, `leaflet.css` and `images/` (the stylesheet finds them beside itself).
- `SHA256SUMS` holds the sha256 of every copied file; the server's `tests/hosting.rs` checks it.
- To change the version: unpack the new package, check its registry sha512, replace the folder (new folder name), update the Transport page's two tags, and regenerate `SHA256SUMS`.
