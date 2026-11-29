#!/usr/bin/env bash
# Point this clone at the tracked hooks in .githooks/ so the pre-commit checks
# run. Idempotent; safe to re-run.
set -euo pipefail

cd "$(dirname "$0")/.."

chmod +x .githooks/*
git config --local core.hooksPath .githooks

echo "core.hooksPath -> .githooks (pre-commit checks enabled)"
