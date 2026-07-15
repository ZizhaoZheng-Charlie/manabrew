#!/usr/bin/env bash
#
# End-to-end release gate for the Diana pod.
#
# Runs, in order:
#   1. Rust workspace fmt + clippy + tests (including per-seat projection
#      unit tests in manabrew-protocol).
#   2. Generated TypeScript type check.
#   3. Frontend unit tests, typecheck, and lint.
#   4. Production build + start smoke test (bun run build && bun run start).
#   5. Patchright headful Chromium E2E smoke test (dianaPod.spec.ts).
#
# Non-zero exit code on any failed step. Requires the workspace to be on the
# latest master (see .cursor/rules/update-the-master-branch-before-pull-request.mdc).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

step() {
  echo ""
  echo "==> $*"
}

step "Rust fmt"
cargo fmt --all -- --check

step "Rust clippy"
cargo clippy --workspace --all-targets --all-features -- -D warnings

step "Rust tests"
cargo test --workspace --all-features

step "Generated TypeScript type check"
bun run generate-types
bun run typecheck

step "Frontend tests"
bun run test

step "Frontend lint"
bun run lint

step "Production build + start smoke test"
bun run build
BUN_START_PID=""
cleanup() {
  if [[ -n "${BUN_START_PID}" ]]; then
    kill "${BUN_START_PID}" 2>/dev/null || true
  fi
}
trap cleanup EXIT
bun run start &
BUN_START_PID=$!
sleep 8
if ! kill -0 "${BUN_START_PID}" 2>/dev/null; then
  echo "bun run start exited immediately — production start smoke test failed" >&2
  exit 1
fi

step "Patchright headful Chromium E2E"
# The workspace rule PATCHWRIGHT-STRICTRULE forbids the Cursor IDE browser.
# We invoke Patchright's Playwright-compatible runner directly.
bunx playwright test tests/e2e/dianaPod.spec.ts

echo ""
echo "All Diana pod release gates passed."
