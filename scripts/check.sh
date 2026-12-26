#!/usr/bin/env bash
# Runs every check of the repository on this computer, in Podman.
# JOBS limits the compiler jobs (4).
set -euo pipefail
export JOBS=${JOBS:-4}
cd "$(dirname "$0")/.."
for script in scripts/*.sh realtime/*.sh realtime/scripts/*.sh; do
  bash -n "$script"
done
features=(--features speech-core/transcribe-cpp)
cd realtime
./build-in-podman.sh fmt --check
./build-in-podman.sh test --locked
./build-in-podman.sh test --locked "${features[@]}"
./build-in-podman.sh clippy --locked --all-targets -- -D warnings
./build-in-podman.sh clippy --locked --all-targets "${features[@]}" -- -D warnings
