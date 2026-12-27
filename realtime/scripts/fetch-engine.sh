#!/usr/bin/env bash
# Puts the ready-built speech engine (transcribe.cpp, MIT) into DIR, laid out for
# TRANSCRIBE_DIR, so that cargo links to it instead of compiling its C++:
#
#   scripts/fetch-engine.sh DIR
#
# Its version is that of transcribe-cpp in speech-core/Cargo.toml.
# ENGINE_TGZ=/path/to/transcribe-native-….tar.gz skips the download.
set -euo pipefail
[[ $# -eq 1 && $1 != -* ]] || {
  sed -n '2,/^set /{/^#/s/^# \{0,1\}//p}' "$0" >&2
  exit 2
}
version=0.6.0
case $(uname -sm) in
  "Linux x86_64")
    name=linux-x86_64-cpu-vulkan
    sum=6c5825c73f98f7413c66450fabb31e9c3213434f9491356aa78e09ea8964da6d
    ;;
  "Darwin x86_64")
    name=macos-x86_64-cpu
    sum=0b5382a82b973c6d2bed58a6fb309af0eb863fc3296a220d5f548dc2c7c3967f
    ;;
  "Darwin arm64")
    name=macos-arm64-metal
    sum=fd0449374270bf29e38669dbb503d9ab646b0ee6f04a6fff208f2e76c41bde2a
    ;;
  *)
    echo "this script knows no engine for $(uname -sm)" >&2
    exit 1
    ;;
esac
name=transcribe-native-$version-$name

[[ $(cat "$1/sum" 2>/dev/null) != "$sum" ]] || exit 0
mkdir -p "$(dirname "$1")"
new=$(mktemp -d "$1.XXXXXX")
trap 'rm -rf "${new:?}"' EXIT
tgz=${ENGINE_TGZ:-}
if [[ -z $tgz ]]; then
  tgz=$new/engine.tgz
  curl -fL --retry 3 --retry-all-errors -sS -o "$tgz" \
    "https://github.com/handy-computer/transcribe.cpp/releases/download/v$version/$name.tar.gz"
fi
# What macOS calls sha256sum takes other options.
if [[ $(uname -s) == Linux ]]; then
  echo "$sum  $tgz" | sha256sum --check --quiet --strict
else
  echo "$sum  $tgz" | shasum -a 256 --check --status || {
    echo "$tgz has another checksum" >&2
    exit 1
  }
fi
mkdir "$new/lib"
tar -xzf "$tgz" -C "$new/lib" --strip-components=1
rm -f "$new/engine.tgz"
mv "$new/lib/licenses" "$new/licenses"
cat >"$new/lib/transcribe-link.json" <<'JSON'
{"shared": true, "module_dir": "lib", "lib_dir": "lib", "libraries": ["transcribe"]}
JSON
echo "$sum" >"$new/sum"
chmod 755 "$new"
rm -rf "${1:?}"
mv "$new" "$1"
trap - EXIT
