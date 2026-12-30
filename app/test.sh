#!/bin/sh
# Rookery's tests in two parts. The speed tests time one frame against a
# fixed limit (Home under 2 ms), so they run alone, after everything else,
# where other tests can't share the cores. Fails if either part fails.
set -e
cd "$(dirname "$0")"
cargo test --release "$@" -- --skip speed_tests::
cargo test --release "$@" speed_tests:: -- --test-threads 1
