#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin:$PATH"
export CARGO_PROFILE_RELEASE_STRIP=none
port="$("$HOME/projects/bin/portboard" get goatwand-studio)"
cargo build --locked --offline --release --manifest-path studio/Cargo.toml
exec python3.12 -B studio/serve.py --store target/studio-local --port "$port"
