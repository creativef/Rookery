# T11: Stop works and failures read clearly

Milestone: M2 · Type: build · Depends on: T10

## What to build
Stop kills the running process (and its children) and marks the item stopped. Signed-out, not-installed, rate-limited and crashed runs each show one plain sentence in the chat with a fix (for example a Sign in button).

## Blocks
Timeouts and cancel; error handling

## Done when
- [ ] Stop on a running fake CLI ends the process within 2 seconds and the queue moves on
- [ ] each of the four failure outputs from the fake CLI shows its own message and no panic

## How to test
Code tests with the fake CLI.

## Needs from you
None
