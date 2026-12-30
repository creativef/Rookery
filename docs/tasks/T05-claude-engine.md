# T05: A Claude agent answers for real, streaming into the chat

Milestone: M1 · Type: build · Depends on: T03, T04

## What to build
Add `engines/claude.rs`: run `claude -p --output-format stream-json --verbose` with the agent's folder as its working directory and the message as the prompt. Parse its JSON lines into `EngineEvent`s (record a real sample into `tests/samples/claude.jsonl`). In `model.rs`, when an agent's engine is Claude, send queued messages to the engine instead of `scripted_reply`, and append streamed text to one reply bubble.

## Blocks
Structured output parsing; error handling

## Done when
- [ ] the parser turns `tests/samples/claude.jsonl` into the expected text, tool call and usage events
- [ ] a queued message to a Claude agent runs the engine; the reply grows as events arrive; the UI keeps drawing at normal speed
- [ ] the scripted reply is no longer used for Claude agents

## How to test
Code tests: parser and model wiring with the fake CLI. By hand: one real question to a Claude agent in a test folder.

## Needs from you
None

## Log
- [technical] The sample in tests/samples/claude.jsonl is hand-written in the documented stream-json shape, not recorded yet. T06 replaces it with a real recording.
- [technical] Every run passes `--permission-prompts none` so it can never hang on an approval; refusals show in the chat. Workspace and Full both map to `--permission-mode acceptEdits` for now, Ask to `default`. Full mapping is T15.
- [technical] The engine runs in its own process group; Stop and the 30-minute timeout send SIGTERM to the group, then SIGKILL after 1.5 s.
- [product] A run cut short by quitting Rookery does not restart by itself: the agent comes back Paused and you press resume.
- [plan] Only the new files were formatted with rustfmt; the old code was never formatted, and a whole-repo format waits for git (T00).
