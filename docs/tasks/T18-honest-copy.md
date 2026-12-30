# T18: The README and Settings say what Rookery really does

Milestone: M4 · Type: build · Depends on: T17

## What to build
Rewrite the README intro: local-first, online for model calls, engines are Codex and Claude via their CLIs. Remove the keychain claim from Settings and say instead that each provider's tool keeps its own sign-in. Remove "Key check skipped".

## Blocks
None

## Done when
- [ ] a grep for "offline", "no network" and "keychain" in README and src finds no false claim
- [ ] settings screenshot shows the new text

## How to test
Grep check. App test: settings screenshot.

## Needs from you
None
