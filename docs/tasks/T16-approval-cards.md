# T16: Ask first shows an approval card you accept or decline

Milestone: M3 · Type: build · Depends on: T15

## What to build
For Ask first, route the engine's permission requests to an approval card in the chat (the model already has `Approval`). Decline stops that action; accept lets it run. If a CLI's headless mode can't ask mid-run, fall back to: the run stops and asks before continuing, and record that in the plan.

## Blocks
Autonomy guardrails; prompt-injection defence

## Done when
- [ ] with the fake CLI, a permission request shows a card; Decline sends a denial and the action doesn't run
- [ ] by hand: an Ask first agent asked to delete a file shows a card first, per engine

## How to test
Code tests with the fake CLI. By hand per engine.

## Needs from you
None
