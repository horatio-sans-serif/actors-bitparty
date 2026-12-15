#!/bin/bash
set -euo pipefail
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
out="assess/evidence/$(git rev-parse --short HEAD)"
mkdir -p "$out"
capture() {
  local file="$1"
  shift
  if [[ -e "$out/$file.txt" ]]; then echo "Evidence exists. Use a new output directory." >&2; exit 1; fi
  { printf '$ '; printf '%q ' "$@"; printf '\n'; "$@"; } > "$out/$file.txt" 2>&1 || { tail -30 "$out/$file.txt"; exit 1; }
  grep -E 'test result:|WebKit passed|attempts' "$out/$file.txt" || tail -2 "$out/$file.txt"
}
{ date -u; sw_vers; uname -m; rustc -V; cargo -V; swiftc --version; python3.12 --version; git branch --show-current; git rev-parse HEAD main; } > "$out/machine.txt"
capture all cargo test --offline --locked --all-features
capture example-tests cargo test --offline --locked --all-features --example bandplan
capture minimal cargo test --offline --locked --no-default-features
for name in ping_pong broadcast supervisor; do capture "$name" cargo run --locked --offline --example "$name"; done
capture bandplan cargo run --locked --offline --features serde --example bandplan
capture driver swiftc -parse-as-library examples/bandplan/test_editor.swift -o target/webkit-check
capture webkit python3.12 -B examples/bandplan/test_editor.py target/debug/examples/bandplan target/webkit-check
