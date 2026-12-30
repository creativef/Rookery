# T01: Your agents survive a crash mid-save

Milestone: M0 · Type: build · Depends on: T00

## What to build
Write `state.json` to a temp file in the same folder, then rename it over the old one. When the file can't be read on load, move it to `state.broken-<time>.json` and show a toast instead of silently starting fresh. Move the folder from `Application Support/openbot` to `Application Support/rookery`, copying the old file across once.

## Blocks
Safe file writes; error handling

## Done when
- [ ] (Safe writes) a test kills the write halfway (temp file left behind) and the previous state still loads
- [ ] a test with a corrupt `state.json` keeps the corrupt file as `state.broken-*.json` and shows the toast
- [ ] a test with only the old `openbot` folder loads its data from the new `rookery` folder

## How to test
Code tests using a temp HOME. By hand: quit and reopen, agents are still there.

## Needs from you
None
