# T19: Only real engines appear when you create an agent

Milestone: M4 · Type: build · Depends on: T18

## What to build
Hide Sol, Lumen, Verse, Halo, Kite, Lantern, Ember, Local and Custom from the new-agent picker; keep the code behind a `placeholder_engines` setting off by default. Saved agents on a hidden engine show "Pick an engine" instead of running the script.

## Blocks
None

## Done when
- [ ] the picker lists only Claude and Codex by default
- [ ] a saved agent on Sol loads without panic and asks for an engine

## How to test
Code tests. App test: `--view new` screenshot.

## Needs from you
None
