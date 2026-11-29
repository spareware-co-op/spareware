//! The program loads nothing from outside websites (the owner, 29 Nov): every library and font a page
//! uses is in the repository and served by our own server. Needs no database.
//!
//! - `design/vendor/<package>-<version>/` holds each library with its licence, a README naming its
//!   source, version and registry sha512, and a `SHA256SUMS` of its files; the sums are checked here
//!   (the same pattern as the Roboto files in `engine-text`), so a changed or added file fails.
//! - No page or script under `app/` or `demo/` refers to an outside address for code, styles or
//!   fonts: a script or link tag, an import map, `@import`, `url(...)`, a module import, a worker, or
//!   a script or link made in code. Links a person can click, and the data the Transport demo asks
//!   other services for, are not code and are not looked at; map tile addresses are, since the map
//!   library loads them as images, and only the hosts in [`TILE_HOSTS`] are allowed.
//! - Every vendored file a page names exists.

// The server denies these outside tests (Cargo.toml). Tests may use them, as the other tests do.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    reason = "tests; the rules are for the server's own code"
)]

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The only outside addresses a page's code names: the Transport demo's map tiles. They are the
/// demo's data (the picture of the ground under the roads), not code, so they stay outside; the
/// demo's "About the data" box lists them (`HOSTS` in `demo/transport/js/ui-dialogs.js`).
const TILE_HOSTS: &[(&str, &str)] = &[
    (
        "server.arcgisonline.com",
        "background map tiles (light and dark grey, with labels)",
    ),
    (
        "tile.openstreetmap.org",
        "background map tiles (OpenStreetMap)",
    ),
    (
        "basemaps.linz.govt.nz",
        "aerial map tiles (needs the person's own key)",
    ),
    (
        "api.tomtom.com",
        "live speed tiles drawn on the map (only with the person's own key)",
    ),
];

fn construct() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn repo() -> PathBuf {
    construct().join("../..")
}

/// Every file under `dir`, but not a build output folder (`pkg`, `pkg-kernel`).
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(fs::DirEntry::path);
    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.starts_with("pkg") {
                files(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// An address that leaves this site.
fn outside(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://") || s.starts_with("//")
}

/// The text after `at`, past spaces, an opening bracket and a quote.
fn after(text: &str, at: usize) -> &str {
    text.get(at..).unwrap_or("").trim_start_matches(|c: char| {
        c == ' ' || c == '\t' || c == '(' || c == '"' || c == '\'' || c == '`'
    })
}

/// Every place `needle` is in `text`, as the text after it.
fn following<'a>(text: &'a str, needle: &str) -> Vec<&'a str> {
    text.match_indices(needle)
        .map(|(i, _)| after(text, i + needle.len()))
        .collect()
}

/// The value of attribute `name` in a tag's text.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!("{name}="))?;
    let rest = tag.get(at + name.len() + 1..)?;
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'');
    match quote {
        Some(q) => rest.get(1..)?.split(q).next(),
        None => rest.split(|c: char| c.is_whitespace() || c == '>').next(),
    }
}

/// What in `text` loads code, a style or a font from outside: one line of words each.
fn outside_loads(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    // A script or link tag, in a page or in a string that makes one.
    for (tag, attr) in [("<script", "src"), ("<link", "href")] {
        for (i, _) in text.match_indices(tag) {
            let end = text
                .get(i..)
                .and_then(|t| t.find('>'))
                .map_or(text.len(), |e| i + e);
            let body = text.get(i..end).unwrap_or("");
            if let Some(v) = attribute(body, attr)
                && outside(v)
            {
                found.push(format!("{tag} {attr}={v}"));
            }
        }
    }
    // An import map names where each module comes from.
    for (i, _) in text.match_indices("type=\"importmap\"") {
        let rest = text.get(i..).unwrap_or("");
        let block = rest.split("</script>").next().unwrap_or("");
        for v in following(block, ": ") {
            if outside(v) {
                found.push(format!(
                    "import map entry {}",
                    v.split(['"', '\'']).next().unwrap_or(v)
                ));
            }
        }
    }
    // Styles and fonts: `@import` and `url(...)`.
    for (needle, what) in [("@import", "@import"), ("url(", "url(")] {
        for v in following(text, needle) {
            if outside(v) {
                found.push(format!(
                    "{what} {}",
                    v.split(['"', '\'', ')']).next().unwrap_or(v)
                ));
            }
        }
    }
    // Modules, workers and scripts made in code.
    for (needle, what) in [
        ("import(", "import("),
        ("importScripts(", "importScripts("),
        ("Worker(", "Worker("),
        (".src =", ".src ="),
        (".src=", ".src="),
        ("from '", "import from"),
        ("from \"", "import from"),
        ("import '", "import"),
        ("import \"", "import"),
    ] {
        for v in following(text, needle) {
            if outside(v) {
                found.push(format!(
                    "{what} {}",
                    v.split(['"', '\'', '`', ')']).next().unwrap_or(v)
                ));
            }
        }
    }
    found
}

/// A map tile template's host: any address with `{z}` in it.
fn tile_hosts(text: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for (i, _) in text.match_indices("{z}") {
        let head = text.get(..i).unwrap_or("");
        let start = head.rfind(['\'', '"', '`']).map_or(0, |s| s + 1);
        let url = head.get(start..).unwrap_or("");
        if outside(url) {
            let host = url
                .trim_start_matches("https://")
                .trim_start_matches("http://");
            hosts.push(host.split('/').next().unwrap_or(host).to_owned());
        }
    }
    hosts
}

#[test]
fn the_scanner_sees_each_way_a_page_loads_from_outside() {
    let bad = [
        r#"<script src="https://host.example/a.js"></script>"#,
        r#"<link rel="stylesheet" href="//host.example/a.css">"#,
        r#"<script type="importmap">{ "imports": { "x": "https://host.example/x.js" } }</script>"#,
        r#"@import url("https://host.example/a.css");"#,
        r"@font-face { src: url('https://host.example/f.woff2'); }",
        r"const m = await import('https://host.example/m.js');",
        r#"import { a } from "https://host.example/m.js";"#,
        r"new Worker('https://host.example/w.js')",
        r"s.src = 'https://host.example/s.js';",
        r#"h.innerHTML = '<link rel="stylesheet" href="https://host.example/a.css">';"#,
    ];
    for text in bad {
        assert!(!outside_loads(text).is_empty(), "not seen: {text}");
    }
    let fine = [
        r#"<script src="../../../../design/vendor/x/y.js"></script>"#,
        r#"<link rel="stylesheet" href="/connect.css">"#,
        r#"<a href="https://host.example/page" target="_blank">a link a person clicks</a>"#,
        r"const r = await fetch('https://host.example/data.json');",
        r#"<link rel="icon" href="data:image/svg+xml,%3Csvg%3E">"#,
        r#"{ "imports": { "x": "/design/vendor/x.js" } }"#,
    ];
    for text in fine {
        assert!(outside_loads(text).is_empty(), "wrongly seen: {text}");
    }
    assert_eq!(
        tile_hosts("url: 'https://tile.example/{z}/{x}/{y}.png', b: 'https://a.example/x'"),
        ["tile.example"]
    );
}

#[test]
fn no_page_or_script_loads_code_styles_or_fonts_from_outside() {
    let mut all = Vec::new();
    files(&construct().join("app"), &mut all);
    files(&construct().join("demo"), &mut all);
    let mut seen = 0;
    let mut bad = Vec::new();
    let mut tiles = Vec::new();
    for path in &all {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !["html", "js", "mjs", "css"].contains(&ext) {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        seen += 1;
        let name = path
            .strip_prefix(construct())
            .unwrap_or(path)
            .display()
            .to_string();
        for what in outside_loads(&text) {
            bad.push(format!("{name}: {what}"));
        }
        for host in tile_hosts(&text) {
            tiles.push((name.clone(), host));
        }
    }
    assert!(seen > 50, "the scan reached the pages and scripts ({seen})");
    assert!(
        bad.is_empty(),
        "outside addresses for code, styles or fonts:\n{}",
        bad.join("\n")
    );
    assert!(
        !tiles.is_empty(),
        "the map tiles are found, so this check reads them"
    );
    let unlisted: Vec<String> = tiles
        .into_iter()
        .filter(|(_, host)| !TILE_HOSTS.iter().any(|(h, _)| h == host))
        .map(|(name, host)| format!("{name}: {host}"))
        .collect();
    assert!(
        unlisted.is_empty(),
        "not listed map tile hosts (TILE_HOSTS):
{}",
        unlisted.join(
            "
"
        )
    );
}

#[test]
fn every_vendored_package_is_what_its_sums_say_and_says_where_it_came_from() {
    let vendor = repo().join("design/vendor");
    let mut packages = 0;
    for entry in fs::read_dir(&vendor).unwrap().flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        packages += 1;
        let name = entry.file_name().to_string_lossy().into_owned();
        let sums = fs::read_to_string(dir.join("SHA256SUMS"))
            .unwrap_or_else(|_| panic!("{name}: SHA256SUMS"));
        let mut listed = Vec::new();
        for line in sums.lines().filter(|l| !l.trim().is_empty()) {
            let (hash, file) = line
                .split_once("  ")
                .unwrap_or_else(|| panic!("{name}: a sum line: {line}"));
            let bytes = fs::read(dir.join(file))
                .unwrap_or_else(|_| panic!("{name}: {file} is listed but missing"));
            assert_eq!(
                hex::encode(Sha256::digest(&bytes)),
                hash,
                "{name}: {file} is not what SHA256SUMS says"
            );
            listed.push(file.to_owned());
        }
        let mut here = Vec::new();
        files(&dir, &mut here);
        for f in here {
            let rel = f
                .strip_prefix(&dir)
                .unwrap_or(&f)
                .to_string_lossy()
                .replace('\\', "/");
            if rel != "SHA256SUMS" && rel != "README.md" {
                assert!(listed.contains(&rel), "{name}: {rel} is not in SHA256SUMS");
            }
        }
        assert!(
            listed.iter().any(|f| f == "LICENSE"),
            "{name}: its LICENSE is copied and summed"
        );
        let readme = fs::read_to_string(dir.join("README.md")).unwrap_or_default();
        assert!(
            readme.contains("sha512-"),
            "{name}: its README gives the registry's sha512"
        );
        assert!(
            readme.contains("Source:") && readme.contains("Licence:"),
            "{name}: source and licence"
        );
    }
    assert!(
        packages >= 2,
        "the 3D drawing library and the map library are vendored"
    );
}

#[test]
fn every_vendored_file_a_page_names_is_there() {
    let mut all = Vec::new();
    files(&construct().join("app"), &mut all);
    files(&construct().join("demo"), &mut all);
    let mut named = 0;
    for path in &all {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !["html", "js", "css"].contains(&ext) {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        for (i, _) in text.match_indices("design/vendor/") {
            let rest = text.get(i + "design/vendor/".len()..).unwrap_or("");
            let file = rest
                .split(['"', '\'', '`', ')', ' ', '>'])
                .next()
                .unwrap_or("");
            if file.is_empty() || file.ends_with('/') {
                continue; // a folder (an import map's prefix): its files are named where they are used
            }
            named += 1;
            assert!(
                repo().join("design/vendor").join(file).is_file(),
                "{}: names design/vendor/{file}, which is not there",
                path.display()
            );
        }
    }
    assert!(named >= 4, "the pages name the vendored files ({named})");
}
