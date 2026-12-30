# T10: A Codex agent answers for real, streaming into the chat

Milestone: M2 · Type: build · Depends on: T09

## What to build
Add `engines/codex.rs`: run `codex exec --json` in the agent's folder and parse its JSON lines into `EngineEvent`s (record a sample into `tests/samples/codex.jsonl`).

## Blocks
Structured output parsing

## Done when
- [ ] the parser turns `tests/samples/codex.jsonl` into the expected events
- [ ] a message to a Codex agent streams a real reply into the chat

## How to test
Code tests for the parser. By hand: one real question.

## Needs from you
None
