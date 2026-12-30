# T12: The context gauge shows real tokens, and a conversation picks up where it left off

Milestone: M2 · Type: build · Depends on: T11

## What to build
Feed Usage events into `context_used` and show tokens per run. Store each agent's engine session id in state.json and pass it on the next run (`claude --resume <id>`, `codex exec resume <id>`).

## Blocks
Budget visibility

## Done when
- [ ] usage events from the samples move the gauge by the reported amount
- [ ] the second message of a conversation passes the stored session id to the fake CLI
- [ ] the session id survives a save/load round trip

## How to test
Code tests.

## Needs from you
None
