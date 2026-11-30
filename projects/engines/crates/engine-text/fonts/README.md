# Bundled fonts

Roboto, release v2.138 (2 Aug 2017) of the project's own repository, https://github.com/googlefonts/roboto
(tag `v2.138`, commit `0e11861ecb9e6ce4336f47b556f3d12ba72c3f46`), under the Apache License, Version 2.0.
It is the font family Spare Construct's text uses (the owner's call, 29 Nov 2026). Nothing else was
fetched, and the font files are not edited.

The four faces and the licence were taken, unchanged, from the release's asset `roboto-unhinted.zip`
(4,324,398 bytes, sha256 `70f64c718510a601fbcf752aafe644314dacaeb85474dc689c89787c4a72a728`). Each file's own
checksum is in `roboto/SHA256SUMS`, and a test (construct-text's `tests/fonts.rs`, which CI runs) checks every bundled file against it, so a
changed or damaged font is a failing build. `NOTICE` names the font and its licence; `roboto/LICENSE` is the
licence text.

To change the font, replace the files from a tagged release of the same repository, write the new tag, commit
and checksums here, and run that test.
