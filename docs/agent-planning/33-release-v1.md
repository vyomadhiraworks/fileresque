# 33-release-v1

**Task ID:** REL-1.0.0
**Phase:** Release
**Owner:** 🔵 Developer
**Status:** In review

## Scope

Version 1.0.0, GPL license text, user manual (`site/manual.html`), website and README limited to
what works (ExFAT on macOS), ad-hoc signing, release notes with the tested configuration.

## Implementation Notes (2026-12-08)

User-approved follow-up, with no change to scanning or recovery behaviour:

- Rust pinned to 1.96.0 (`rust-toolchain.toml`)
- Dependencies: `plist`, `tokio`, `url`, `cookie`, `serde_json`, `pin-project-lite`, `rustix`
  updated; workspace crates marked unpublished; `deny.toml` adjusted for them
- CI: macOS runners, frontend built before Rust steps, svelte-check added, Windows build job
  removed, `cargo audit` fails on vulnerabilities only (8 unmaintained/unsound warnings, none in
  our code)
- Tests for the APFS and HFS+ readers on hand-built images; Rust line coverage 71% → 81.7%
- Window drag fixed (`core:window:allow-start-dragging`)
- Site: canonical URL, JSON-LD, `llms.txt`, sitemap, robots; repository and site address filled
  in at deploy time

All CI steps pass on a clean local clone. CI has not yet run on GitHub.

## Known gaps at release

- APFS and HFS+ readers are untested on real disks and report no file names
- Updated dependencies and the drag fix not yet tried in a built app
- Not notarised; Intel and macOS versions other than 26.7 untested
- No Windows or Linux download

## QA Sign-off

**Date:** 2026-12-07
**Coverage:** Rust: 110 tests | Frontend: 93.09% (92 tests)
**Tests run:** cargo test (110 passed, 0 failed) | vitest (92 passed, 0 failed, 93.09% coverage)
**Smoke:** make smoke → PASS (artifact: .smoke/app.png, console.log clean, no errors)
**Documentation verification:**

- README.md claims match code (ExFAT, macOS 1.0, tested 26.7)
- site/index.html claims match code (v1.0, macOS, ExFAT, ratings, offline)
- site/manual.html claims match code (Likely/Maybe/Unlikely ratings, button labels, Scan/Recover/Open folder/Show hidden, Full Disk Access)
- release.yml release notes match tested config
- All internal links resolve within site/ (manual.html, manual.html#install)
- Rating system: High→Likely, Medium→Maybe, Low→Unlikely (verified in FileTable.svelte)
- Version consistency: 1.0.0 across package.json, README, site, Cargo manifests
- Zero network calls verified in code (no network paths in Tauri commands or components)
- Path sanitization verified (MAX_PATH_BYTES capped, control characters stripped)

**Clippy:** 0 warnings

**Fmt:** clean

**Biome:** clean (38 files, 0 issues)

**Svelte-check:** 0 errors

**Code quality:** All unwrap/expect have JUSTIFIED comments; all unsafe blocks have SAFETY comments

**Regressions:** None detected (all 202 tests passing across Rust and frontend)

**Status:** ✅ PASSED — All user-facing claims verified against code. Version 1.0.0 release ready for publication.

## Security Sign-off

**Date:** 2026-12-08
**Reviewer:** Security Agent
**Unsafe blocks reviewed:** 0 (none added in this diff) ✅
**cargo audit:** vulnerabilities fail CI; 8 unmaintained/unsound warnings from Tauri deps printed only (user-approved) ✅
**IPC surface:** `core:window:allow-start-dragging` is a narrow window-drag capability; no new shell or FS access ✅
**Input sanitisation:** no new untrusted input paths in this diff ✅
**Entitlements scope:** no entitlement changes in this diff ✅
**deny.toml:** `[licenses.private] ignore = true` and `allow-wildcard-paths = true` are both scoped to unpublished workspace crates ✅
**Supply chain:** dependency updates are minor version bumps; no new direct network crates; `reqwest 0.13.4` and `hyper 1.10.1` remain transitive Tauri deps — explicit `deny` entries for them are absent from `deny.toml` (pre-existing gap, follow-up below)
**pages.yml sed:** `$REPO` / `$SITE_URL` passed via `env:` block, not inline; `|` delimiter safe with `github.repository` and HTTPS URLs ✅
**JSON-LD:** static metadata filled at deploy time by sed; no dynamic content ✅
**Sensitive content (public repo push):** `.claude/settings.json` (tracked) contains absolute paths with the owner's username on lines 41 and 43; some `docs/agent-planning/` files contain local absolute paths. Strip or gitignore before pushing to a different public repository.

**Follow-up (not blocking):** add explicit `deny` entries for `reqwest`, `hyper`, `ureq` in `deny.toml` with a `skip` list for the Tauri transitive entries, to enforce the zero-network invariant at the supply-chain level.

**Status:** ✅ APPROVED — no new security regressions introduced by this diff.

## QA Sign-off (Follow-up commits: 2026-12-08)

**Requirement:** No change to scanning or recovery behaviour. VERIFIED

- Core logic untouched: engine.rs, probability.rs, exfat.rs, Tauri command handlers
- Changes are: Rust version pin, dependency updates, CI refactor, new parser tests, minor UI fix, site metadata

**Tests:**

- Rust: 120 passed (↑ from 110; +10 APFS/HFS+ parser tests)
- Frontend: 92 passed, 93.09% coverage
- Smoke: PASS

**Code quality:**

- Clippy: 0 warnings
- Fmt: clean
- Biome: 38 files, 0 issues
- Svelte-check: 0 errors

**CI/CD changes sound:**

- Rust toolchain: 1.96.0 (pinned intentionally)
- Workflow: macOS only (Windows removed per user), frontend build before Rust, cargo audit runs (8 unmaintained/unsound warnings acknowledged)
- deny.toml: private workspace crates ignored, path wildcards allowed (sound)
- Pages workflow: **__REPO__** and **__SITE_URL__** placeholders filled by sed at deploy (portable)

**Site claims:** All existing claims unchanged. New metadata added (canonical, schema.org, llms.txt, sitemap, robots). No functional content changes.

**Status:** PASSED — Follow-up commits ready for merge and tag. All checks pass locally. CI not yet run on GitHub.
