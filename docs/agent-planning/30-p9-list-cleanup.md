# 30-p9-list-cleanup

**Task ID:** P9-T01
**Phase:** Less noise (approved UX order, item 2)
**Owner:** 🔵 Developer
**Status:** Done

---

## Overview

The result list shows tens of thousands of entries, mostly noise, and the rating is visible only
after clicking a row.

## Scope

- Rating on every row, with a progress bar that fills while ratings are computed
- Hide system and hidden files (`.` and `_` prefixes, `Thumbs.db`, `desktop.ini`) unless asked
- Filter by type (Images, Video, Audio, Documents), "Likely only", search, sort
- Rating fix: `._` companion files are checked as AppleDouble, not as the type in their name

## Out of Scope

- Folder tree (next branch), choosing file types before a scan, recovering several files at once

## Dependencies

- Blocked by: P8-T01

---

## [DEV] Plan

- `quick_rating` in `probability.rs`: free state of sampled blocks, head of the first block only.
  The detail panel keeps the full assessment and overrides the row rating when a file is opened.
- `rate_files` command, batches of 500, volume sources only (ExFAT device or image).
- Filtering and sorting as pure functions in `src/lib/utils/files.ts`.

## Edge Cases

- New scan or disk change while rating: stale batches are dropped
- No volume source: rows stay unrated
- Filters leave nothing: say so
- A filter hides the open file: the detail panel and Recover close
- Accepted limit: a row can read "Likely" and drop to Low when opened, because only the full check
  sees zeroed blocks past the first one. Reading every block of every file is too slow.

## Test Plan

| Case | Input | Expected | Branch covered |
|------|-------|----------|----------------|
| quick_rating | free/used, matching/foreign/zero head | High, Low | rating |
| AppleDouble | `._a.jpg` with its magic | match | signature |
| filtering | mixed names, each filter and sort | expected ids | list logic |
| page | scan then rate | row shows rating | wiring |

---

## Revisit: deleted-file recovery test (not yet run)

Deferred until this UI exists. No deleted file has yet been confirmed recovered intact.

1. On the real drive: turn on "Likely only", recover a few files, check that they open.
2. On a throwaway ExFAT disk image: copy a photo, note its `shasum`, delete it, scan the image,
   recover it and compare the hashes. This separates a code defect from overwritten data.

If step 2 differs, or "Likely" files do not open, fix recovery before further UI work.

---

## Implementation Notes

Built as planned. Review fixes: sample addresses are computed without expanding extents (SF-01),
a filter change that hides the open file closes the panel, and the list is not re-sorted after each
rating batch. Not seen with real results on screen or timed on a large drive; `make smoke` renders
only the empty window.

## QA Sign-off

Approved 2026-12-03 (QA agent) at commit 93a9369, after one rejection: 105 Rust and 84 frontend
tests pass, lint and `bun run check` clean, `make smoke` pass.
