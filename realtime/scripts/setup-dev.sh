#!/usr/bin/env bash
# Installs live dictation for this user: the binary, the GGUF engine with its
# libraries, the ONNX Runtime CPU library and, if given, the GigaAM-v4 model
# under ~/.local/share/kwispr-live, plus the menu entry and its icon under
# ~/.local/share. No unit and no autostart: that is a switch in the settings
# window. Without MODEL_DIR the model is downloaded from the settings window.
#
#   scripts/setup-dev.sh [MODEL_DIR]
#
# Builds in Podman if it is installed, otherwise with the cargo of this computer
# (the packages it needs are in the Containerfile). LIVE_BUILD=podman|host decides.
# ORT_TGZ=/path/to/onnxruntime-linux-x64-1.32.0.tgz skips the download.
set -euo pipefail

if [[ $# -gt 1 || ${1:-} == -* ]]; then
    sed -n '2,/^set /{/^#/s/^# \{0,1\}//p}' "$0" >&2
    exit 2
fi
model=
[[ $# -eq 0 ]] || model=$(realpath -e -- "$1")
dir=$(cd "$(dirname "$0")/.." && pwd)
dest=$HOME/.local/share/kwispr-live
# shellcheck source=live-lib.sh
source "$dir/scripts/live-lib.sh"

model_sums='
9275213b5135aee3a15c667f0744513285f7771ada16b9c79f3ee45e8f3552fd  gigaam-mobile.bin
087ea392f825547ecc707e37f091d31ab211ec3ca2ee23dd86298d07621d4545  rnnt_dynamic_e2e_decoder.onnx
4964b0a350f35c78da1d100705b83fe05dfdf95e8535b970192985385f366ed7  rnnt_dynamic_e2e_joint.onnx
5fd2b06f0a83b1206d88b2a32c5785bcdf261005cc176aa65b74c4d94ca3ac84  rnnt_dynamic_stream_frontend.onnx
840505479a4386f3473d7a8851c8e16fc20df87f98b18afbf39add311c88d20a  rnnt_dynamic_stream_step.onnx
'

if [[ -n $model ]]; then
    echo "checking the model in $model"
    (cd "$model" && sha256sum --check --quiet --strict <<<"${model_sums#$'\n'}")
fi

source_root=$(dirname "$dir")
backend=${LIVE_BUILD:-}
if [[ -z $backend ]]; then
    if command -v podman >/dev/null; then backend=podman; else backend=host; fi
fi
live_build "$source_root" "$backend"

tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
live_fetch_onnxruntime "$tmp"
live_place "$source_root" "$(live_release_dir "$backend")" "$tmp/libonnxruntime.so.1.32.0" \
    "$dest" "${XDG_DATA_HOME:-$HOME/.local/share}"

if [[ -n $model ]]; then
    while read -r _ name; do
        [[ -n ${name:-} ]] || continue
        # MODEL_DIR may be the installed model itself.
        [[ $model/$name -ef $dest/model/$name ]] || install -m 644 "$model/$name" "$dest/model/$name"
    done <<<"$model_sums"
fi

echo "installed; start \"Kwispr Live\" from the menu or run $dest/bin/kwispr-live"
