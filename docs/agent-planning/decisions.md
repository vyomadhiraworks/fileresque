# Decision Log

> Append-only. Managed by 🟠 TPM. All architectural and product decisions are recorded here with rationale.

---

## [DECISION-001] — Framework Selection: Tauri 2 + Rust over Golang WASM

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Initial technology selection for file recovery desktop application.  
**Options considered:**
- A: Golang WASM — familiar Go ecosystem, but WASM sandbox blocks raw disk I/O and privilege escalation
- B: Tauri 2 + Rust — native Rust backend with full OS access, WebView frontend, code-signed binaries
**Decision:** B — Tauri 2 + Rust  
**Rationale:** Raw disk access at `/dev/rdiskN` and `\\.\PhysicalDriveN` is fundamentally incompatible with a WASM sandbox. Rust provides compile-time memory safety which is critical when parsing untrusted binary data from disk. Tauri 2 supports custom macOS entitlements and Windows UAC manifests required for elevated disk access.  
**Consequences:** Rust learning curve for frontend developers; however, business logic is cleanly separated into crates, so frontend work remains in TypeScript/Svelte.

---

## [DECISION-002] — macOS as Primary Target

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Resource allocation across two platforms.  
**Options considered:**
- A: Equal priority macOS + Windows from the start
- B: macOS primary; Windows secondary (same codebase, platform-gated modules)
**Decision:** B — macOS primary  
**Rationale:** Owner-specified priority. APFS parsing is more complex than NTFS; tackling the harder problem first reduces risk. The shared `crates/core` types and trait abstractions ensure Windows can be added without architectural rework.  
**Consequences:** NTFS parser (P2-T03) and Windows disk enum (P1-T02) are Phase 2 tasks but share the same crate structure as macOS equivalents. Windows installer (P5-T02) is final phase.

---

## [DECISION-003] — No App Store Distribution for v1

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** macOS App Store requires entitlement approval for raw disk access; review timeline is uncertain.  
**Options considered:**
- A: Target Mac App Store for wider distribution
- B: Direct download (DMG + notarisation) for v1; App Store as v2 target
**Decision:** B — Direct download for v1  
**Rationale:** The `com.apple.security.files.all` entitlement (Full Disk Access) is unlikely to be approved by Apple for a third-party app without a lengthy review process. Notarised DMG allows Gatekeeper-compatible distribution on Day 1.  
**Consequences:** P5-T01 focuses on notarisation only; App Store provisioning is out of scope for v1.

---

## [DECISION-004] — Frontend Framework: Svelte

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Tauri 2 supports React, Svelte, Vue, and vanilla JS. Need lightweight reactive UI.  
**Options considered:**
- A: React — large ecosystem, familiar to most frontend devs
- B: Svelte — compile-time reactivity, smaller bundle, no virtual DOM overhead
- C: Vue — good middle ground
**Decision:** B — Svelte  
**Rationale:** Tauri's WebView is a constrained environment; Svelte's compile-time approach produces smaller, faster JS bundles than React. File table rendering (10k+ rows) benefits from Svelte's direct DOM manipulation. Aligns with minimum-dependencies philosophy.  
**Consequences:** Developers unfamiliar with Svelte must review Svelte 5 runes syntax; however Svelte's learning curve is lower than React's ecosystem complexity.

---

## [DECISION-006] — App Name: FileResque

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Working name "RescueDisk" superseded by designer-proposed "FileResque" during Phase 0 design brief.  
**Options considered:**
- A: RescueDisk — descriptive, literal, less distinctive
- B: FileResque — punny portmanteau ("rescue" + "resque"), memorable, brand-friendly  
**Decision:** B — FileResque  
**Rationale:** Better brand recall; works as an app icon word-mark; the play on "rescue" communicates purpose without being clinical. Aligns with the high-end hardware tool aesthetic.  
**Consequences:** All agents must use "FileResque" in user-facing strings, docs, and bundle identifiers. Internal crate names (`rescuedisk-core` etc.) may retain working names until P5 packaging — update in P5-T01/T02.

---

## [DECISION-007] — Frontend Animation: GSAP (Approved External Dependency)

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Designer spec requires spring-physics button depressions and tension/release easing for neumorphic state transitions. CSS `transition` on `box-shadow` causes layout-thread jank.  
**Options considered:**
- A: CSS transitions only — zero JS dependency, but `box-shadow` transitions are notoriously janky and cannot express spring physics
- B: GSAP (GreenSock) — industry-standard animation library; ~30KB gzipped; handles `box-shadow` without jank via `gsap.to()`  
**Decision:** B — GSAP approved as a frontend dependency  
**Rationale:** Neumorphic design is the core visual language. Janky shadow transitions would undermine the "physical, tactile" feel that differentiates FileResque. GSAP is a mature, well-audited library with no network calls at runtime. This is a frontend JS dependency — does not affect the Rust minimum-deps philosophy.  
**Consequences:** `gsap` added to `package.json`. CSS `transition` is banned for interactive state changes (allowed only for non-interactive `opacity`). Developer agent must import GSAP in component setup and follow animation specs from designer.

---

## [DECISION-005] — Async Runtime: Tokio

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Disk scanning is long-running and must not block the UI thread.  
**Options considered:**
- A: Tokio — de facto async runtime; Tauri 2 uses it internally
- B: async-std — alternative runtime
- C: No async; use threads only
**Decision:** A — Tokio  
**Rationale:** Tauri 2 already depends on Tokio; using a second async runtime would cause conflicts. `tokio::spawn_blocking` cleanly handles CPU-bound disk parsing without blocking the async executor. Streaming results via `tokio::sync::mpsc` channels maps naturally to Tauri event emission.  
**Consequences:** All disk I/O code must be `spawn_blocking`-aware; pure async `await` on blocking syscalls is forbidden.

---

## [DECISION-008] — Single Colorway: Firmament Dark Palette Only (No Light Theme)

**Date:** 2026-06-26  
**Decided by:** User (recorded by TPM)  
**Context:** Phase 0 design brief (v1.0) included a full light-theme surface stack and light-theme text stack as a "system-preference fallback." This prompted review of whether maintaining two complete theme sets is justified for a v1 launch.  
**Options considered:**
- A: Ship both dark (Firmament) and light themes, with `prefers-color-scheme` media query switching
- B: Ship dark (Firmament) palette only; treat any future light-mode request as new scope
**Decision:** B — Single colorway, Firmament dark palette only  
**Rationale:** User-directed. Maintaining two complete, WCAG-audited, neumorphically-correct theme sets doubles the design surface and QA burden for no confirmed user requirement at v1. The Firmament palette was designed as the product's primary visual identity, not a fallback. Neumorphism in light mode requires a fully separate shadow calibration, which represents significant extra work.  
**Consequences:** The Designer is removing all light-theme material from `docs/design/design-brief.md` and `src/lib/styles/tokens.css`. Any `@media (prefers-color-scheme: light)` blocks are prohibited in production CSS. Future requests to add a light mode must be logged as Phase 6+ scope — they are not a bug fix or a minor addition.

---

## [DECISION-009] — Ratify `--color-text-dim` (#c8cfd9) as Supplementary Token

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** The `designer.md` agent definition specifies a two-tier text stack: `--color-text-primary` (#f9f8f6) and `--color-text-secondary` (#8a94a6), plus `--color-text-disabled` (#4a5466). The Designer introduced a third mid-tier token `--color-text-dim: #c8cfd9` during the Phase 0 brief, positioned between primary and secondary, for use on card subtitles, disk names in lists, and icon labels that accompany visible text.  
**Options considered:**
- A: Ratify — keep the 3-tier stack (primary > dim > secondary > disabled)
- B: Reject — collapse to the agent-def 2-tier stack; any content needing a mid-brightness can use primary or secondary as-is
**Decision:** A — Ratify `--color-text-dim`  
**Rationale:** FileResque is a data-dense utility where typographic hierarchy directly affects scan-result legibility. The gap between #f9f8f6 (14.9:1) and #8a94a6 (5.1:1) on the dark surface is large; a disk name in a disk-list card is neither a headline nor a timestamp, and forcing it into one of those two buckets would flatten hierarchy that genuinely exists. The token is additive — it does not rename, shadow, or conflict with any agent-def token. Its contrast ratio (10.0:1 on `--color-bg-surface`) is WCAG AAA. The Designer has already referenced it in the icon-labelling rule in §8 and the deviation note in §3.  
**Deviation note:** This token is outside the pinned `designer.md` token set. It must be treated as a named extension, not a replacement. Component specs must still default to `--color-text-secondary` for secondary text; `--color-text-dim` is only appropriate where a sub-heading or prominent metadata item is semantically brighter than a supporting label but not a primary headline.  
**Consequences:** `--color-text-dim: #c8cfd9` is a ratified design token. Developer agent must include it in `src/lib/styles/tokens.css`. QA must verify contrast on all surfaces where it is used.

---

## [DECISION-010] — Titlebar Approach: Hybrid (Native Traffic Lights + Custom Title Area)

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Phase 0 design brief §11 raised a `[TPM_QUERY]` on whether to use (A) a fully custom neumorphic titlebar, (B) the native macOS transparent titlebar as-is, or (C) a hybrid — native traffic-light buttons with a custom title area overlaid. This decision affects the App shell in P0-T03 only.  
**Options considered:**
- A: Fully custom titlebar — maximum design control, full neumorphic integration, more implementation work, known edge cases with macOS window management (Mission Control thumbnails, Stage Manager, full-screen mode, system accessibility overrides)
- B: Native macOS transparent titlebar — stock traffic lights, no design control, simplest implementation
- C: Hybrid — native traffic-light buttons retained; standard titlebar hidden; custom overlay covers only the title/wordmark area
**Decision:** C — Hybrid  
**Rationale:** macOS users have strong muscle-memory expectations for traffic-light button placement and hit-targets. Reimplementing them introduces documented gotchas: hover state mismatches, full-screen transition edge cases, Stage Manager incompatibilities, and potential breakage on macOS point releases. The "macOS first" principle requires favouring native UX correctness. Option C satisfies both constraints: the native buttons remain functional and system-styled (handling accessibility preferences automatically), while the custom title area provides the FileResque wordmark and brand presence without touching window management primitives.  
**Consequences:** P0-T03 (App shell) implements `hiddenTitle: true` in `tauri.conf.json` with `titleBarStyle: "overlay"` on macOS. The drag region is declared via `data-tauri-drag-region` on the title area div. Windows secondary platform: native titlebar only (Option B equivalent), as the hybrid approach is macOS-specific. Developer agent must gate the title area render with a platform check.

---

## [DECISION-011] — Font Bundling: Bundle Both Inter and JetBrains Mono (woff2)

**Date:** 2026-06-26  
**Decided by:** TPM  
**Context:** Phase 0 design brief §11 raised a `[TPM_QUERY]` on whether to (A) bundle Inter + JetBrains Mono as woff2 (~240KB), (B) use system fonts only, or (C) bundle Inter only and use system monospace. HARD CONSTRAINT from CLAUDE.md: zero network calls — any web-font CDN import is unconditionally prohibited; woff2 bundled in the app binary is the only mechanism for non-system fonts.  
**Options considered:**
- A: Bundle both Inter (variable, ~120KB) + JetBrains Mono (subset ASCII + Latin Extended A, ~120KB) — consistent visual identity on macOS and Windows, no FOUT, fully offline
- B: System fonts only — zero bundle cost, but `system-ui` on macOS (SF Pro) vs Windows (Segoe UI) produces different metrics; system mono is Menlo (macOS) vs Consolas/Courier New (Windows), making cross-platform QA non-deterministic
- C: Bundle Inter only + system monospace — UI consistent, data display varies per platform
**Decision:** A — Bundle both Inter and JetBrains Mono  
**Rationale:** JetBrains Mono disambiguation is not merely aesthetic for FileResque — it is functional. All filenames, paths, inode IDs, sector addresses, and byte counts render in `--font-mono`. A user deciding whether to recover a file named `l1br4ry` vs `I1brary` in Menlo vs Consolas will get inconsistent character disambiguation across platforms. JetBrains Mono was specifically engineered for 0/O, 1/l/I disambiguation at small sizes, which aligns directly with the file-data display use case. The ~240KB bundle cost is negligible for a native desktop binary. Option C (Inter + system mono) is a false economy: it saves ~120KB but degrades QA reproducibility and creates a two-class user experience between macOS and Windows.  
**Consequences:** `src-tauri/` bundle includes `assets/fonts/Inter-variable.woff2` and `JetBrainsMono-subset.woff2`. `@font-face` declarations in `tokens.css` reference local paths only — no `url()` pointing to any external host. Font subsetting for JetBrains Mono: weight 400 + 500, ASCII + Latin Extended A only (covers all expected disk metadata). Developer agent must add font files to the Tauri bundle in `tauri.conf.json` `resources` array.

---

## [DECISION-012] — JS Toolchain: Bun + Biome (replaces pnpm + ESLint/Prettier)

**Date:** 2026-06-26
**Decided by:** User (recorded by TPM)
**Context:** P0-T01 scaffold was initially set up with pnpm as package manager and ESLint + Prettier for linting and formatting. User directed switch to Bun and Biome exclusively.
**Options considered:**
- A: pnpm + ESLint + Prettier — mature ecosystem, high configurability, three separate tools
- B: Bun + Biome — single fast runtime/package manager (Bun) + single fast linter+formatter (Biome), fewer config files
**Decision:** B — Bun + Biome
**Rationale:** User-directed. Biome replaces both ESLint and Prettier with a single, fast, zero-config-by-default tool. Bun replaces pnpm as the package manager and script runner. Reduces toolchain surface area.
**Consequences:** `package.json` scripts use `biome check`, `biome format`, `biome ci`. `Makefile` uses `bun` throughout. `tauri.conf.json` `beforeDevCommand`/`beforeBuildCommand` use `bun`. No `.eslintrc`, no `.prettierrc` — `biome.json` is the single JS/TS style config. `@biomejs/biome` is the only linting/formatting devDependency. All CI lint steps use `bun biome ci .`.

---

## [DECISION-013] — Build Toolchain Peer-Version Pinning (vite ↔ vite-plugin-svelte)

**Date:** 2026-06-27
**Decided by:** User (recorded by TPM)
**Context:** P2 shipped with `@sveltejs/vite-plugin-svelte@4.0.4` while `vite@6.4.3` was installed. The plugin's peer range is `vite: ^5.0.0` — a silent major mismatch. The result was two separate Svelte runtime instances in the bundle: the compiler injected `svelte/internal/client` (which owns the component context) from one copy, while user code's `import { onDestroy } from 'svelte'` resolved to the other. The public-API copy read a `null` component context → `TypeError: Cannot read properties of null (reading 'r')` on mount → the entire page rendered blank. The failure reproduced in BOTH the dev server and the production `rollup` build, and was invisible to `vitest` (which runs in jsdom with the `svelteTesting` browser condition and never exercises the real Vite build path).
**Options considered:**
- A: Pin nothing; let `^` ranges float and fix breakage reactively
- B: Treat the `vite` ↔ `vite-plugin-svelte` major versions as a coupled pair that must be verified on every bump
**Decision:** B — peer-version coupling is a hard rule
**Rationale:** A silent peer-dependency major mismatch produced a total, app-wide runtime crash with a cryptic error far removed from its cause. Lockfile pinning alone is insufficient because a future `bun update` or `vite` bump can reintroduce the skew. The constraint must be written down so any agent touching the build toolchain checks it deliberately.
**Rule:** `@sveltejs/vite-plugin-svelte` major MUST satisfy the installed `vite` major (vite 6 → plugin ≥ 5; vite 7 → plugin ≥ 6). On any bump of `vite`, `svelte`, `@sveltejs/kit`, or `@sveltejs/vite-plugin-svelte`, verify the `peerDependencies` ranges of all four against the installed versions BEFORE marking the task done. The canonical symptom of a violation is `Cannot read properties of null (reading 'r')` (dual Svelte runtime instance) — a blank page on mount.
**Consequences:** Resolved by upgrading to `@sveltejs/vite-plugin-svelte@5.1.1`. The QA gate now includes a runtime smoke check (see DECISION-014) so a dual-instance regression cannot pass review on green unit tests alone.

---

## [DECISION-014] — QA Gate Requires a Mechanical Runtime Smoke Check with Evidence

**Date:** 2026-06-27
**Decided by:** User (recorded by TPM)
**Context:** P2 passed implementation with green `cargo test` and `vitest` suites, yet `make dev` produced a blank window (two independent defects: the DECISION-013 dual-Svelte crash, and an 8-byte stub `icon.icns` that panicked Tauri startup). The QA agent definition already required "happy path works end-to-end in dev build" (qa.md), but it was a soft checkbox with no required artifact, so it was tickable without ever launching the app. Unit tests are necessary but not sufficient: jsdom + `svelteTesting` resolves Svelte differently than the real Vite/Tauri build, so the exact failing path was never executed.
**Options considered:**
- A: Rely on the QA agent's diligence to actually run the dev build (status quo)
- B: Convert the runtime check from a judgment-call checkbox into a mechanical, evidence-producing gate
**Decision:** B — the runtime gate must be mechanical and falsifiable
**Rationale:** "Trust the reviewer to remember" is exactly what failed. A checkbox can be rationalised; a build artifact cannot. The fix is to make "the app actually boots and renders" an executable check that emits proof (a screenshot of the mounted root UI + an assertion of zero console errors), and to require that proof in the sign-off. Green unit tests are downgraded from "sufficient for sign-off" to "necessary but not sufficient."
**Rule:** No QA sign-off without (1) the app launching and rendering its root UI, verified by an executable smoke check, not visual inspection alone, and (2) a captured artifact (screenshot + console-error log showing zero errors) referenced in the `## QA Sign-off` block. Unit/coverage gates remain mandatory but never substitute for the runtime check.
**Consequences:** `make smoke` added (boots the dev server, loads it headless, asserts the root element is present and the console is error-free). `qa.md` and the CLAUDE.md Task Completion Checklist updated to require the smoke artifact. Applies retroactively: P2 tasks must pass `make smoke` before their QA gate is closed.

---

## [DECISION-015] — `check_probability` IPC Signature Takes the Full Entry + Disk, Not `(inode_id, disk_id)`

**Date:** 2026-06-30
**Decided by:** TPM
**Context:** The feature breakdown specifies `check_probability(inode_id: u64, disk_id: String) -> Result<ProbabilityReport, AppError>` (P3-T02). The probability engine (P3-T01) needs the file's **extent list** to sample blocks — that data lives only in the `DeletedFileEntry` produced during the scan. An `inode_id` alone cannot be turned back into extents without re-running the full filesystem scan and re-locating the record, which is slow (a second whole-disk pass) and lossy (MVP scanner is a best-effort heuristic walk; a re-scan is not guaranteed to surface the same inode).
**Options considered:**

- A: Keep `(inode_id, disk_id)`; cache every scanned `DeletedFileEntry` server-side keyed by inode so the command can look extents up
- B: Pass the full `DeletedFileEntry` and `DiskInfo` from the frontend, which already holds both (the entry from `scan:file_found`, the disk from `get_disks`)
**Decision:** B — pass the full objects
**Rationale:** The frontend is already the source of truth for the displayed row and the selected disk; both objects are in hand at click time. Round-tripping them to Rust is a few KB and avoids a server-side scan-result cache (extra state, lifetime/eviction questions, memory growth on large scans) purely to satisfy a narrower signature. The narrower signature buys nothing here because the engine's input is the extent list, not the id.
**Consequences:** Tauri command is `check_probability(entry: DeletedFileEntry, disk: DiskInfo) -> Result<ProbabilityReport, AppError>`. The frontend `DeletedFileEntry` / `DiskInfo` TS interfaces already mirror the Rust structs, so no new serialisation surface. If a future "re-assess from history" feature needs id-only lookup, that is new scope and can add the cache then.

---

## [DECISION-016] — Probability Result Rendered in a Docked Detail Panel, Not Inline-Expanded Within the Virtualised Row List

**Date:** 2026-06-30
**Decided by:** TPM (with 🟣 Designer)
**Context:** P3-T02 spec says "Result: inline expandable panel below row." The `<FileTable>` from P2-T05 is a **fixed-row-height virtual list** (`ROW_HEIGHT = 40`, windowed render with a transform offset). Variable-height inline expansion inside a row breaks the windowing math: scroll position, `visibleStart/visibleEnd`, and the spacer height all assume uniform rows. Supporting one expanded row would require per-row height bookkeeping and a measured-offset virtual list — a substantial rewrite of a component whose 10k-row performance is already QA-gated.
**Options considered:**

- A: Inline expand within the row list (rewrite virtualisation to variable-height)
- B: Render the selected file's report in a detail panel docked below the results list; clicking a row selects it and populates the panel
**Decision:** B — docked detail panel
**Rationale:** The information goal (show tier, breakdown, warnings for the clicked file) is fully met by a detail panel, without endangering the virtual-list performance contract. A docked panel is also better for keyboard users (one stable focus target) and matches the data-dense, master/detail layout already used by the disk-list → results split. The "inline below row" wording was a presentation suggestion, not a hard requirement; the requirement is "show the report for the clicked file."
**Consequences:** New `<ProbabilityPanel>` component renders the `ProbabilityReport` (loading / loaded / error states). `+page.svelte` tracks `selectedFile` and the panel docks at the bottom of the results pane. `<FileTable>` gains an optional `selectedInode` prop for row highlight; its virtualisation is untouched. The "inline expand" phrasing in the feature breakdown is superseded by this decision.

---

## [DECISION-017] — APFS Free-Bitmap Polarity is Self-Detected, Not Hard-Coded

**Date:** 2026-06-30
**Decided by:** Developer (🔵), ratified by TPM
**Context:** P3-T01's allocation-bitmap cross-reference (deferred by the Phase 2 APFS scanner) was implemented in `crates/disk/src/macos/apfs/spaceman.rs`: resolve the ephemeral `nx_spaceman_oid` through the checkpoint descriptor area → parse `spaceman_phys` → walk chunk-info blocks (cib, and the cab indirection layer) → read each chunk's allocation bitmap. The Apple File System Reference documents the bitmap as one bit per block but the **polarity** (set bit = free, or set bit = allocated) is easy to get backwards, and there are no signed/notarised real-disk fixtures available in this environment to confirm it empirically. In a recovery tool an inverted bitmap is a *dangerous* error: it would label reusable blocks as safe (false High) or recoverable blocks as lost (false Low).
**Options considered:**

- A: Hard-code the polarity per a reading of the spec and ship it
- B: Self-detect polarity at runtime by counting bits and matching against the authoritative per-chunk `ci_free_count`; if neither interpretation matches, return "unknown"
**Decision:** B — self-detecting, self-validating polarity
**Rationale:** Each `chunk_info` carries `ci_free_count`, the ground-truth number of free blocks in that chunk. `detect_polarity` counts set vs clear bits over the chunk and picks the interpretation whose free-bit count equals `ci_free_count`. This makes the parser correct regardless of which polarity Apple uses, AND doubles as a structural-integrity check: if the byte offsets are wrong or the block is corrupt, neither count will match and the query returns `None` ("unknown") rather than a fabricated answer. Failure is contained — any parse error at any stage (`spaceman` resolution, cib/cab walk, bitmap read, polarity match) degrades gracefully to "allocation unknown", so the probability engine caps at Medium instead of trusting bad data.
**Consequences:** `DeviceProbe::is_free` now returns real `Some(true|false)` on APFS volumes whose space manager parses, unlocking the **High** tier in production. The `None` ("unknown") path remains as the safe fallback. `nx_spaceman_oid` is now captured in `NxSuperblock`. Pure helpers (`detect_polarity`, `bit_is_set`, `find_chunk`, `uniform_chunk_free`, the cib/checkpoint parsers) are unit-tested with synthetic fixtures; full on-disk validation against a real APFS volume is still recommended before GA and is tracked as a Phase 5 hardening item.

---

## [DECISION-018] — Pre-flight Refinements: `size_bytes` Sizing, BSD-Device Same-Disk, `Option` on Cancel

**Date:** 2026-06-30
**Decided by:** Developer (🔵), ratified by TPM
**Context:** P4-T01 (destination picker & pre-flight) needed three small clarifications where the feature breakdown's wording did not map cleanly onto the implemented Phase 1–3 types. None changes product scope; each narrows the spec conservatively, so they are logged here rather than raised as blocking `[TPM_QUERY]`s.
**Decisions:**

- **(a) Space sizing uses `DeletedFileEntry.size_bytes`, not `estimated_recoverable_bytes`.** The spec says `file.estimated_recoverable_bytes * 1.1`. Using the full `size_bytes` (which is always ≥ the estimate) means the reservation is never too small, and — critically — `preflight_recovery` does not need a `ProbabilityReport` argument, so the user can run pre-flight before (or without) an assessment. The 10% buffer is computed integer-only (`n + n/10`) to avoid float casts (clippy pedantic).
- **(b) Same-disk detection compares the BSD whole-disk id, not the hardware serial.** The spec says "compare disk serial". `DiskInfo.serial` is frequently `None` on macOS (diskutil does not always surface it). `statfs` `f_mntfromname` yields a reliable backing device (`/dev/disk3s1s1`) that `normalize_disk_id` reduces to `disk3` and compares against `DiskInfo.id`. This is both more available and more directly correct (it answers "is the destination on the disk I am reading from?"). Windows uses the drive letter as a best-effort proxy; a physical-disk IOCTL mapping is deferred.
- **(c) `pick_destination_folder` returns `Result<Option<String>, AppError>`, not `Result<String, AppError>`.** User cancellation is a normal outcome and is represented as `Ok(None)`, keeping `Err` strictly for failures.

**Rationale:** Each refinement uses data the system actually has (sizes and ids from the scan/enumeration) instead of data it often lacks (per-file estimates, serials), while staying on the safe side of every check.
**Consequences:** Tauri commands: `pick_destination_folder(app) -> Result<Option<String>, AppError>` and `preflight_recovery(entries: Vec<DeletedFileEntry>, source: DiskInfo, dest_path: String) -> Result<PreflightResult, AppError>`. `PreflightError` is now `#[serde(tag = "kind")]` (internally tagged) to match the pre-existing `src/lib/types.ts` discriminated union. `tauri-plugin-dialog` added (invoked only from Rust; no new frontend capability). `libc` added to `crates/disk` (macOS) for `statfs`.

---

## [DECISION-019] — Windows Packaging (P5-T02) Skipped for MVP

**Date:** 2026-07-01
**Decided by:** User + TPM
**Context:** P5-T02 (Windows NSIS/MSI installer, `signtool`, UAC manifest) requires a Windows environment to build and validate. The maintainer has no way to test on Windows.
**Decision:** Skip P5-T02. macOS remains the primary (and only shipped) target for this release. The Windows-specific code already written (disk enumeration IOCTLs, NTFS scanner scaffolding) stays in-tree behind `#[cfg(target_os = "windows")]` but is unpackaged and unverified.
**Consequences:** No Windows installer or CI build is gated on green for release. If Windows shipping is revived later, P5-T02 is re-opened as new scope. `feature-breakdown-phase.md` P5-T02 is superseded by this decision.

---

## [DECISION-020] — Project Licence: GPL-3.0-or-later (Strong Copyleft)

**Date:** 2026-07-01
**Decided by:** User
**Context:** The maintainer wants FileResque to be "fully open source, always open source" — i.e. it and every derivative must remain free software, never made proprietary or paywalled-as-closed.
**Options considered:**

- A: Permissive (MIT/Apache-2.0) — allows anyone to close-source a fork
- B: **GPL-3.0-or-later** — copyleft; derivatives must stay GPL
- C: AGPL-3.0 — copyleft + network-use clause
**Decision:** B — GPL-3.0-or-later.
**Rationale:** Copyleft is required for the "always open source" goal (rules out A). GPLv3 (not v2) is mandatory because the dependency tree contains Apache-2.0 crates, which are GPL-compatible only under v3. AGPL's extra clause (C) protects a network-service loophole that does not apply — FileResque is a zero-network desktop app — so plain GPLv3 is the correct fit. GPLv3 also adds an explicit patent grant and anti-tivoization terms.
**Consequences:** `license = "GPL-3.0-or-later"` set on all four crates (via `[workspace.package]`) and in `package.json`. The prior README "MIT" line was corrected. The `LICENSE` file must contain the canonical GPLv3 text (fetched from gnu.org — see setup notes). `deny.toml`'s *dependency* licence allow-list is unaffected (it governs third-party deps, not FileResque's own licence). GPL permits selling copies but forbids proprietary relicensing; brand protection for the name/logo is handled separately as a project mark, not by the code licence.

---

## [DECISION-021] — ExFAT Recovery From a User-Made Disk Image

**Date:** 2026-11-29
**Decided by:** User
**Context:** The target drive is ExFAT, which had no scanner. Raw device reads need admin rights, which Full Disk Access does not give.
**Options considered:**

- A: `/usr/libexec/authopen` — app obtains a read-only handle after a macOS password prompt
- B: User creates an image file in Terminal; the app reads that file
**Decision:** B. The user was not comfortable with A.
**Rationale:** The app never elevates, and recovery works on a copy instead of the original drive.
**Consequences:** ExFAT is added to scope (P6-T01). The Full Disk Access popup is removed from the app shell. Imaging needs free space equal to the partition size. Physical drives are still listed but cannot be scanned directly.

---

## [DECISION-022] — Direct Read-Only Device Access With an Admin Prompt; All-Platform Scope

**Date:** 2026-12-03
**Decided by:** User
**Context:** The product goal is deleted-file recovery on macOS, Windows and Linux, from internal and external disks, across filesystems, to a different disk. Reading raw devices needs administrator rights on all three.
**Decision:** The user accepts an administrator password prompt. On macOS the app uses `/usr/libexec/authopen` for a read-only descriptor and never runs as root. Linux is added to scope.
**Rationale:** Full Disk Access does not grant raw device reads. Imaging needs spare space as large as the partition.
**Consequences:** Supersedes the "B" choice in DECISION-021 as the main path; disk images stay supported. Roadmap, one branch each: (1) macOS access and partition listing, (2) ExFAT direct, (3) FAT32 and NTFS on macOS, (4) Windows, (5) APFS and HFS+ fixes, (6) Linux and ext4, (7) carving, then further filesystems.
