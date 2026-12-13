#!/usr/bin/env bash
# The single command the docs promise: format, lint, test, then check the docs.
set -euo pipefail

cd "$(dirname "$0")/.."

cargo +nightly fmt
cargo clippy
cargo test
scripts/check-docs.sh
scripts/check-layers.sh
