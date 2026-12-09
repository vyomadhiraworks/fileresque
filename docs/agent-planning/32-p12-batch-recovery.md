# 32-p12-batch-recovery

**Task ID:** P12-T01
**Phase:** Correct recovery and folder browsing
**Owner:** 🔵 Developer
**Status:** Done

## Overview

"Open folder" did nothing; only one file could be recovered at a time; the user saw files rated Low
that recovered intact.

## Scope

- `open_destination` command: opens the last batch's destination, takes no path from the webview
- Checkboxes on files, folders and the list header; one batch keeps the folder structure below the
  folder being browsed
- Scanner walks existing folders before deleted records, so a renamed folder's stale record no
  longer reports its existing files as deleted

## Security notes

Folder names are untrusted: each is sanitised, existing symbolic links are not followed, and each
created folder is checked again against the source disk.

## Open

- Files removed through the Trash recovering badly while directly deleted ones recover: cause not
  known. Needs a controlled test on the drive.
- Fragmented files with no recorded layout are not reassembled.

## QA Sign-off

Approved 2026-12-07 (QA agent): 92 frontend tests, Rust tests, lint, `bun run check` and
`make smoke` pass. Not exercised on a real drive.

## Security Sign-off

Approved 2026-12-07 (Security agent). Follow-up: `recover_files` takes the destination path from the
webview; canonicalise and source-check it before `open_destination` reveals it.
