#!/bin/bash
set -euo pipefail
export CARGO_TARGET_DIR="$RUNNER_TEMP/fixture-build"
cargo build --locked -p landlock
paths=()
while IFS= read -r -d '' d; do paths+=(-L "dependency=$d"); done < <(find "$CARGO_TARGET_DIR/debug" -type d \( -name out -o -name deps \) -print0)
rustc --edition=2024 -D warnings "${paths[@]}" --extern landlock="$CARGO_TARGET_DIR/debug/liblandlock.rlib" tools/write-check.rs -o "$RUNNER_TEMP/write-check"
