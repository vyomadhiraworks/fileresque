# 27-p7-raw-access
**Task ID:** P7-T01
**Phase:** Direct device access (DECISION-022, step 1)
**Owner:** 🔵 Developer
**Status:** Done

---

## Overview
List partitions as scan sources and provide a read-only way to read one on macOS.

## Scope
- `disk::sector`: device-path validation and a sector-aligned `Read + Seek` adapter
- `disk::macos::authopen`: read-only descriptor from `/usr/libexec/authopen`
- Disk enumeration returns partitions instead of partitioned whole disks

## Out of Scope
- Wiring the descriptor into scan and recovery (step 2)
- Windows and Linux access

## Dependencies
- Blocked by: none

---

## [DEV] Plan
- `raw_device_path(id)` accepts `disk<N>` and `disk<N>s<M>` only; shared by all callers.
- `SectorReader<R: ReadAt>`: positioned reads, so one descriptor can be shared without a seek race.
- `authopen::open_readonly(id)`: run `authopen -stdoutpipe -o 0 <path>` with a socket as stdout,
  receive the descriptor with `recvmsg` / `SCM_RIGHTS` (`libc`, already a dependency).
- Partitions come from `AllDisksAndPartitions`; firmware and reserved partitions are hidden.

## Edge Cases
- Password prompt cancelled or refused: `PermissionDenied`
- Reply without a descriptor, or unexpected control message: `PermissionDenied`
- Unaligned offsets and lengths; reads at and past the end of the device
- Disk without a partition table: listed as a whole disk

## Test Plan

| Case | Input | Expected | Branch covered |
|------|-------|----------|----------------|
| device_path | valid and hostile ids | path or error | validation |
| aligned_reads | unaligned offset/length | inner reads aligned, bytes match | adapter |
| end_of_device | read at/after length | 0 bytes | bound |
| fd_received | socket carrying a descriptor | readable file | SCM_RIGHTS |
| no_fd | closed socket, plain data | none | refusal |
| refused | helper exits without replying | PermissionDenied | open_with |
| partitions | sample plist | partitions, hidden ones dropped | listing |

---

## Implementation Notes
Built as planned. The two earlier device-path validators were replaced by `raw_device_path`.

- `authopen::open_readonly` has no caller yet; step 2 wires it in.
- Not verified on real hardware: the password prompt, reading a mounted volume, and the
  partition listing output. Tests use a socket pair, a stand-in helper and sample data.
- Until step 2, partitions show a Scan button; ExFAT ones still report an unsupported file system.

## Open Questions / TPM Queries
None

---

## QA Sign-off
Approved 2026-12-03 (QA agent): 97 Rust tests pass, clippy and fmt clean, `bun run check` 0 errors,
`make smoke` pass. Rust coverage not measured (`llvm-tools-preview` missing).

## Security Sign-off
Approved 2026-12-03 (Security agent): no blockers. Follow-ups:
- close any extra descriptors from `authopen`, and check `MSG_CTRUNC` (low)
- `SectorReader` overflows if `len` is within 4 KiB of `u64::MAX` (low)
- `quick-xml` advisories RUSTSEC-2026-0194 and -0195 through `plist`, present before this branch
