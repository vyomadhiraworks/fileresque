# 29-p8-content-check

**Task ID:** P8-T01
**Phase:** Correct recovery and honest rating
**Owner:** 🔵 Developer
**Status:** Done

---

## Overview

Files recovered from the real drive did not open. A recovered `.jpg` held no picture data, yet
free blocks were enough to rate files High.

## Scope

- Rating: Low, with a warning, when the first block does not match the file extension
- `verify_live` example: compare an existing file read from the raw partition with the OS copy

## Out of Scope

- Repair or carving, per-row ratings in the list, list filtering and folder tree

## Dependencies

- Blocked by: none

---

## [DEV] Plan

- `content_matches(name, head)` in `probability.rs`; unknown extensions are left unjudged.
- `ExFat::find_live(path)` and a read-only example binary that uses it through `authopen`.

## Edge Cases

- No name, no extension or unknown type: rating unchanged
- Head shorter than the signature: mismatch

## Test Plan

| Case | Input | Expected | Branch covered |
|------|-------|----------|----------------|
| signatures | matching and foreign heads | true, false, none | table |
| overwritten | free blocks, wrong head | Low, warning | rating |
| find_live | live, deleted, bad paths | only live file | lookup |

---

## Implementation Notes

Real drive, 2026-12-03 (run by the user): existing files read from the raw partition matched the
operating system copy; the reported result was a 223385-byte, one-cluster file in a subfolder.
Multi-cluster files and the deleted-file path were not confirmed on hardware.

A path containing `?` was reported as not found. Likely cause, unconfirmed: macOS stores a
stand-in character on ExFAT, so on-disk names differ from the displayed ones.

## Open Questions / TPM Queries

None

---

## QA Sign-off

Approved 2026-12-03 (QA agent): 103 Rust tests pass, lint and `bun run check` clean, `make smoke`
pass. Developer note: some valid files may still be rated Low (PDF or MP3 with leading padding,
older `.mov` layouts); this affects only the rating.

## Security Sign-off

Approved 2026-12-03 (Security agent): no blockers. The `quick-xml` advisories predate the branch.
