# T08: Settings shows each engine: installed, signed in, which account

Milestone: M2 · Type: build · Depends on: T06

## What to build
Add an Engines section to Settings with one card per engine (Claude, Codex). Each card shows Not installed (with the install command), Signed out, or Signed in as <account>, from `claude auth status` and `codex login status`, checked on start and on demand off the UI thread.

## Blocks
Screen states; error handling

## Done when
- [ ] the fake CLI's three status outputs give the three card states (code test of the status parser)
- [ ] status checks run in the background and the screen shows "Checking…" meanwhile
- [ ] `cargo run -- --view settings` screenshot shows both cards

## How to test
Code tests for status parsing. App test: settings screenshot.

## Needs from you
None
