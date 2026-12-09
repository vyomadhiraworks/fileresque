# 31-p11-folder-browser

**Task ID:** P11-T01
**Phase:** Folder tree (approved UX order, item 3)
**Owner:** 🔵 Developer
**Status:** Done

## Overview

Results were one flat list. The user wants to walk from the drive root to where each file was.
Some large files recovered from free blocks open only partly.

## Scope

- ExFAT scanner records each file's folder and whether its cluster layout was guessed
- Folder browser: subfolders with counts, breadcrumbs, search below the current folder
- `.Trashes` stays visible as "Trash"; other hidden folders follow "Show hidden"
- A guessed layout is never rated High, and the detail panel says why
- `diagnose` example: counts why files rate Low

## Out of Scope

Recovering a whole folder or several files at once; reassembling fragmented files

## Notes

- Partly opening large files: suspected cause is a guessed layout on a fragmented file. Not
  confirmed on hardware. Engine writes every listed cluster, so the cluster list is the suspect.
- Recovery test (30-p9): the user reports recovered files open; large ones sometimes only partly.

## Test Plan

| Case | Expected |
|------|----------|
| nested and deleted folders | path recorded |
| chain intact / zeroed / looping | guessed only without an intact chain |
| browse root, subfolder, search | folders with counts, own files, flat matches |
| leave folder with a file open | panel and Recover close |

## QA Sign-off

Approved 2026-12-04 (QA agent) at commit 900cef2, after one rejection (folder rows lacked
`aria-rowindex`): tests, lint, `bun run check` and `make smoke` pass. Not seen with real results.

## Security Sign-off

Approved 2026-12-04 (Security agent). Its two follow-ups (path length cap, control characters in
`diagnose` output) were fixed in 900cef2.
