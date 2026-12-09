# 26-p6-exfat-image
**Task ID:** P6-T01
**Phase:** ExFAT recovery from disk image (DECISION-021)
**Owner:** 🔵 Developer
**Status:** Done

---

## Overview
Recover deleted files from an ExFAT drive without elevating the app. The user copies the
partition to an image file in Terminal; FileResque scans that file and writes recovered files to
a folder.

## Scope
- ExFAT parser: boot sector, directory walk, deleted entry sets, FAT chains, allocation bitmap
- "Open disk image" in the disk panel, wired to scan, probability, pre-flight and recovery
- Remove the Full Disk Access popup from the app shell (the app needs no raw access)

## Out of Scope
- Raw device access (`authopen`), whole-disk images with partition tables, FAT32, NTFS on macOS
- Carving (signature search)
- Existing defects: partition detection, APFS/HFS+ block 0, "Open destination folder"

## Dependencies
- Blocked by: none

---

## [DEV] Plan
- `crates/disk/src/exfat.rs`: `ExFat<R: Read + Seek>` — pure, cross-platform.
  Extents are cluster numbers, so the same volume serves scan, probe and recovery.
- `src-tauri/src/commands/image.rs`: picker, `ImageState`, adapters for `ExtentReader` and
  `BlockProbe`. The webview never supplies the image path: `DiskInfo.id` is the constant
  `"image"` and Rust resolves it from state.
- `scan.rs`, `recovery.rs`, `disk_watch.rs`: branch on the image id.
- `DiskList.svelte`: "Open disk image…" button.

## Edge Cases
- Hostile or damaged metadata: out-of-range clusters, huge lengths, directory loops, bad checksums
- Deleted file with zeroed FAT chain: assume contiguous (may be wrong if fragmented)
- Files inside a deleted directory still flagged in use: report them
- Truncated image: unreadable directories skipped, unreadable file clusters zero-filled

## Test Plan

| Case | Input | Expected | Branch covered |
|------|-------|----------|----------------|
| deleted_contiguous | deleted set, NoFatChain | name, size, one extent, bytes match | main flow |
| live_file | in-use set | not reported | filter |
| fragmented_chain | intact FAT chain | two extents | chain |
| zeroed_chain | FAT zeroed | contiguous guess | fallback |
| deleted_directory | in-use child | reported | inherited deletion |
| directory_loop | dir points at root | terminates | seen set |
| bad_ranges | cluster/length out of range | skipped | validation |
| not_exfat | zeroed boot sector | UnsupportedFilesystem | boot check |
| bitmap | bit set / clear | allocated / free | bitmap |
| open_image_ui | button, command result | disk selected | UI |

---

## Implementation Notes
Built as planned, with these differences:

- Directory entry set checksums are not verified; sets are accepted on structure alone.
- Added a bound: no file may be longer than the image, so a crafted cluster count cannot exhaust memory.
- `engine::recover` now accepts `?Sized` readers so device and image sources share one call.
- The disconnection watcher skips the image source.
- Drives with an unknown format show a hint instead of a Scan button.
- `PermissionGate` is no longer mounted. The component and `check_disk_access` remain, unused.

Verification (2026-11-29): `make test`, `make lint`, `bun run check` pass; `make smoke` passes.
Frontend line coverage 85%. Rust coverage not measured (`llvm-tools-preview` missing).
Tested only against synthetic images built in the unit tests; not yet against a volume formatted by an OS.

Known limits: fragmented files with a wiped FAT chain may be corrupt; renamed files can appear as
deleted; no deletion date; whole-disk images with a partition table are rejected.

## Open Questions / TPM Queries
None

---

## QA Sign-off
Approved 2026-12-03 (QA agent): 93 Rust and 74 frontend tests pass, clippy and fmt clean, `make smoke` pass, frontend line coverage 85%. Rust coverage not measured (`llvm-tools-preview` missing), so the 80% threshold is unverified.

## Security Sign-off
Approved 2026-12-03 (Security agent): no blockers. Pre-existing follow-ups:
- `deny.toml` has no ban on network crates (medium)
- the recovery destination path round-trips through the webview (low)
