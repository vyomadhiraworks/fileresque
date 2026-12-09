# 25-p1-settings-link-fix
**Task ID:** P1-T03 (bug fix)
**Phase:** P1
**Owner:** 🔵 Developer
**Status:** Done

---

## Overview
"Open System Settings" in the permission modal does nothing. `tauri-plugin-shell` 2.3.5 allows
only `mailto:`, `tel:` and `http(s)://` by default, so the `x-apple.systempreferences:` link is
rejected, and the rejection was not handled.

## Scope
- `tauri.conf.json`: shell `open` validator matching exactly the one settings link
- `PermissionModal.svelte`: show a message if opening fails
- Test that the configured validator accepts the link the button sends

## Out of Scope
- Permission probe, modal wording, raw disk access (see Open Questions)
- "Open destination folder" in `RecoveryModal.svelte` (same root cause; allowing paths needs Security review)

## Dependencies
- Blocked by: none

---

## [DEV] Plan
Replace the default validator with a single-URL regex. This narrows the scope: web, mail and
phone links are no longer openable. No code path uses them.

## Edge Cases
- Open rejected: user sees manual instruction instead of silence

## Test Plan

| Case | Input | Expected | Branch covered |
|------|-------|----------|----------------|
| link_allowed | click button | sent URL matches configured validator | success |
| open_rejected | `open` rejects | alert shown | catch |

---

## Implementation Notes
Built as planned. DECISION-021 later removed the modal from the app shell, so this path is
currently unused.

## Open Questions / TPM Queries
[TPM_QUERY]
From: 🔴 Security
Phase: P1/P2
Task: raw disk access
Question: How should the app get read access to a raw device?
Options: [A] `/usr/libexec/authopen` [B] privileged helper (`SMAppService`) [C] run app as root
Blocking: yes (all real scans)

The `/dev/disk0` probe in `permissions.rs` treats "permission denied" as "no Full Disk Access".
Granting Full Disk Access is not expected to clear it.

---

## QA Sign-off
Approved 2026-12-03 (QA agent): 93 Rust and 74 frontend tests pass, clippy and fmt clean, `make smoke` pass, frontend line coverage 85%. Rust coverage not measured (`llvm-tools-preview` missing), so the 80% threshold is unverified.

## Security Sign-off
Approved 2026-12-03 (Security agent): the shell validator matches only the one settings link.
