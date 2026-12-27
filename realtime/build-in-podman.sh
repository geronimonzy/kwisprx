#!/usr/bin/env bash
# Runs cargo for the workspace in an Arch container; the binary runs on the host.
# Without arguments: a release build.
set -euo pipefail
dir=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=../scripts/podman-network.sh
source "$dir/../scripts/podman-network.sh"
kwisprx_podman_network_args
cache=${KWISPRX_GPUI_CACHE:-$HOME/.cache/kwisprx-build}
jobs=${JOBS:-10}
image=${IMAGE:-kwisprx-build-builder}
[ $# -gt 0 ] || set -- build --release --locked
mkdir -p "$cache/cargo" "$cache/target"
"$dir/scripts/fetch-engine.sh" "$cache/engine"
podman image exists "$image" || podman build "${podman_network_args[@]}" -t "$image" -f "$dir/Containerfile" "$dir"
# The build reads ../VERSION, so the repository is mounted.
podman run "${podman_network_args[@]}" --rm \
    -v "$(dirname "$dir")":/repo:ro -v "$dir":/repo/realtime:z -v "$cache/cargo":/cargo:z -v "$cache/target":/target:z \
    -v "$cache/engine":/engine:ro,z -e TRANSCRIBE_DIR=/engine \
    -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e CARGO_BUILD_JOBS="$jobs" \
    -w /repo/realtime "$image" \
    cargo "$@"
