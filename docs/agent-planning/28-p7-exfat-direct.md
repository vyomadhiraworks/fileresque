# 28-p7-exfat-direct

**Task ID:** P7-T02
**Phase:** Direct device access (DECISION-022, step 2)
**Owner:** 🔵 Developer
**Status:** Done

---

## Overview

Scan, assess and recover deleted files straight from an ExFAT partition, after the macOS
administrator password prompt. No disk image needed.

## Scope

- Starting a scan of an ExFAT partition opens it through `authopen::open_readonly`
- The descriptor is kept for probability, pre-flight and recovery until the next scan
- Existing `ExFat` parser reads through `SectorReader`
- Permission error text no longer says Full Disk Access is the only fix

## Out of Scope

- FAT32 and NTFS (step 3), other operating systems, APFS and HFS+ defects

## Dependencies

- Blocked by: P7-T01

---

## [DEV] Plan

- `commands/image.rs`: `VolumeState` (picked image, plus one open device), `VolumeSource`
  (image path or device handle), `ExFatVolume` over either.
- The webview sends only a disk id. Size and file system come from the disk listing in Rust.
- A new scan always drops the previous device handle, so a re-plugged disk is never read
  through a stale one.

## Edge Cases

- Password prompt cancelled: scan fails with the permission message
- Probability or recovery for a disk that was not scanned: no handle is used
- Device removed after the scan: reads fail and surface as errors

## Test Plan

| Case | Input | Expected | Branch covered |
|------|-------|----------|----------------|
| resolve_device | attached device, matching and other ids | handle only for its id | state |
| begin_scan | start another scan, then resolve | no handle, new id recorded | stale handle |
| destination | forged or other source id | recorded disk still refused | overwrite guard |
| device_volume | handle on a non-ExFAT file | UnsupportedFilesystem | open |
| permission_text | PermissionDenied | mentions administrator password, no path | message |

---

## Implementation Notes

Built as planned. `ImageState` and `ImageVolume` were renamed to `VolumeState` and `ExFatVolume`.

- `permission_text` is covered by the existing `user_message` test in `core`.
- Checks (2026-12-03): 98 Rust and 74 frontend tests pass, lint and `bun run check` clean,
  `make smoke` passes.
- Not verified on real hardware: the password prompt, reading a mounted volume, and whether the
  same-disk check recognises a mounted ExFAT destination on the source disk.

Security finding SF-01 (blocker), fixed: the destination check used only the disk id sent by the
webview. The backend now also records the scanned disk, `recover_files` repeats the check, and
mount sources of the form `scheme://disk8s2` are recognised.

## Open Questions / TPM Queries

None

---

## QA Sign-off

Approved 2026-12-03 (QA agent), including commits 06964a6 and 51c449e: 100 Rust and 74 frontend
tests pass, lint clean, `make smoke` pass. Rust coverage not measured (`llvm-tools-preview`
missing).

## Security Sign-off

Approved 2026-12-03 (Security agent) after SF-01 was fixed, including commit 51c449e.
Follow-up (developer note): the audit log is written to the app data folder, so when the internal
disk itself is the source, the app still writes to it.
