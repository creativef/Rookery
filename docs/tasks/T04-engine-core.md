# T04: Rookery can run an engine in the background and stream its events

Milestone: M1 · Type: build · Depends on: T02

## What to build
Add `app/src/engines/mod.rs`: an `Engine` trait (install check, sign-in status, start run, stop), an `EngineEvent` enum (Text, ToolCall, Usage, Done, Error), and a runner that spawns the CLI as a child process on its own thread and sends events to the UI over `std::sync::mpsc`. Add `tests/fake_cli/`: a small script that prints recorded JSON lines with delays, exits with a chosen code, or hangs.

## Blocks
Background work; timeouts; structured output parsing; tests with a fake CLI

## Done when
- [ ] a run against the fake CLI delivers its events in order while the test thread keeps going
- [ ] (Timeouts) a hanging fake CLI is killed after the set timeout and an Error event arrives
- [ ] a missing binary gives the Error "not installed" and no panic

## How to test
Code tests with the fake CLI.

## Needs from you
None
