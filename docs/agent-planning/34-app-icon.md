# 34 — App icon and website art (v1.0.0)

Agent: 🔵 Developer

## Scope
Replace placeholder icons with the user's beetle art (transparent PNG, no background plate) in the app bundle, app favicon and website. No code or behaviour changes.

## Implementation Notes
- Source: `src-tauri/icons/source-1024.png` (faint background haze, alpha ≤ 32, zeroed; cropped square and resampled to 1024).
- Regenerate: `bun tauri icon src-tauri/icons/source-1024.png -o <tmp>`, copy the files listed in `tauri.conf.json` plus `icon.png`.
- Website: `site/favicon.png` (tab and header), `site/mascot.png` (hero and `og:image`) replace the SVG art.
- Known: the icon has no macOS rounded-square plate. macOS 26 may draw it on its own grey plate. Not checked on a built app.
- `make smoke` PASS. Website screenshot checked in headless Chrome. No security gate (static images and HTML only).

## QA Sign-off

**Icon files verification:**

- 32x32.png: 32×32 PNG ✅
- 128x128.png: 128×128 PNG ✅
- 128x128@2x.png: 256×256 PNG ✅ (2x scaling correct)
- icon.png: 512×512 PNG ✅
- source-1024.png: 1024×1024 PNG ✅
- icon.icns: macOS app bundle format ✅
- icon.ico: Windows app bundle format ✅

All files referenced in `src-tauri/tauri.conf.json` are present and valid.

**Site references verified:**

- site/favicon.png: 128×128 PNG, referenced in both index.html and manual.html ✅
- site/mascot.png: 640×640 PNG, referenced in index.html with correct width/height attributes ✅
- static/favicon.png: 128×128 PNG ✅
- og:image meta tag points to `__SITE_URL__/mascot.png` (placeholder filled at deploy) ✅

**Markup and CSS verification:**

- Old inline SVG favicon completely removed from index.html and manual.html ✅
- Old SVG mascot (hooded rescuer) completely replaced with mascot.png image ✅
- Old CSS for `.brand .mark` (radial gradient, ::before/::after pseudo-elements) completely removed ✅
- New img tag with proper alt text: "FileResque mascot: a friendly white robot beetle carrying a document on its back." ✅
- Brand mark now 36×36 img element (from favicon.png) ✅
- Mascot 640×640 img element with height: auto ✅
- No broken markup or dangling CSS selectors ✅

**Tests and checks:**

- cargo test: 120 passed ✅
- cargo clippy: 0 warnings ✅
- cargo fmt: clean ✅
- biome: 38 files, 0 issues ✅
- svelte-check: 0 errors ✅
- vitest: 92 passed ✅
- make smoke: PASS ✅

**Summary:** All icon files are present, valid, and correctly sized. Website references are clean. Old SVG art completely removed with no broken markup or orphaned CSS. All checks pass locally.

**Status:** ✅ PASSED — Ready for merge.
