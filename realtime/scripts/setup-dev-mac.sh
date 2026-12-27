#!/usr/bin/env bash
# Builds live dictation for macOS and installs it for this user: kwisprx.app with the speech
# engine and, on Apple silicon, the ONNX Runtime library inside, in ~/Applications. With
# --package it installs nothing and writes a zip with the app.
# No autostart: that is a switch in the settings window. Models are downloaded in the app.
#
#   scripts/setup-dev-mac.sh [--package ZIP] [--model DIR] [--ort TGZ]
#
# Needs rustup (`rustup toolchain install 1.100.1`) and Apple's command line tools
# (`xcode-select --install`). The app is for the processor of this Mac. The speech engine is
# downloaded ready-built. --model takes a GigaAM-v4 folder made by export-gigaam.py, for Apple
# silicon only. --ort takes onnxruntime-osx-arm64-1.32.0.tgz and skips its download. Quit the app
# first if it runs.
# The signature is ad-hoc, so macOS takes every new build for another program: allow it again in
# System Settings → Privacy & Security.
set -euo pipefail

usage() {
  sed -n '2,/^set /{/^#/s/^# \{0,1\}//p;}' "$0" >&2
  exit 2
}
package= model= ort=
while [[ $# -gt 0 ]]; do
  [[ $# -ge 2 && -n $2 ]] || usage
  case $1 in
    --package) package=$2 ;;
    --model) model=$2 ;;
    --ort) ort=$2 ;;
    *) usage ;;
  esac
  shift 2
done
[[ $(uname -s) == Darwin ]] || {
  echo "this script is for macOS" >&2
  exit 1
}

root=$(cd "$(dirname "$0")/.." && pwd)
app=$HOME/Applications/kwisprx.app
data="$HOME/Library/Application Support/kwisprx"
id=io.github.geronimonzy.kwisprx
rust=1.100.1 # GPUI needs at least 1.100
ort_name=onnxruntime-osx-arm64-1.32.0
ort_sum=8ddca23f532b9d4fbb279ba9b08dab6c0ac94fdc9aec2eb44a1db7049216c043
export MACOSX_DEPLOYMENT_TARGET=14.0 # what ONNX Runtime needs

check() { # FILE SUM
  echo "$2  $1" | shasum -a 256 --check --status || {
    echo "$1 has another checksum" >&2
    exit 1
  }
}

intel=
if [[ $(uname -m) == x86_64 ]]; then
  intel=1
  if [[ -n $model$ort ]]; then
    echo "GigaAM-v4 needs ONNX Runtime, which does not exist for Macs with an Intel processor" >&2
    exit 1
  fi
fi
if [[ -z $package ]] && ps -axo comm= | grep -Fxq "$app/Contents/MacOS/kwisprx"; then
  echo "kwisprx is running: quit it from its menu bar icon first" >&2
  exit 1
fi

parts=()
if [[ -n $model ]]; then
  while read -r sum name; do
    check "$model/$name" "$sum"
    parts+=("$name")
  done < <(/usr/bin/python3 -I -c '
import json, sys
models = json.load(open(sys.argv[1], encoding="utf-8"))["models"]
for part in next(m for m in models if m["id"] == "gigaam-v4")["parts"]:
    print(part["sha256"], part["name"])
' "$root/live-dictation/catalog.json")
fi

# The folders of this user would be in the programs otherwise. The flags are in every build, so
# that what is packaged is what was tried.
target=${CARGO_TARGET_DIR:-$root/target/app}
export CARGO_TARGET_DIR=$target
sysroot=$(rustc "+$rust" --print sysroot)
CARGO_ENCODED_RUSTFLAGS=$(printf -- '--remap-path-prefix=%s=%s\x1f' \
  "$sysroot" /rust "${CARGO_HOME:-$HOME/.cargo}" /cargo "$(dirname "$root")" /kwisprx)
export CARGO_ENCODED_RUSTFLAGS=${CARGO_ENCODED_RUSTFLAGS%$'\x1f'}

build() {
  cargo "+$rust" build --release --locked --manifest-path "$root/Cargo.toml" "$@"
}
engine=$target/ready-engine
mkdir -p "$target"
"$root/scripts/fetch-engine.sh" "$engine"
build -p live-dictation
# Separately, so that the app itself is built without the native libraries.
TRANSCRIBE_DIR=$engine build -p speech-core --features transcribe-cpp --bin kwisprx-engine

tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
stage=$tmp/kwisprx.app
contents=$stage/Contents
mkdir -p "$contents/MacOS" "$contents/Frameworks" "$contents/Resources/licenses" "$tmp/icon.iconset"
cp "$target/release/kwisprx" "$target/release/kwisprx-engine" "$contents/MacOS"
cp "$target/release/engine-lib/"*.dylib "$contents/Frameworks"

licenses=$contents/Resources/licenses
if [[ -z $intel ]]; then
  if [[ -z $ort ]]; then
    ort=$tmp/ort.tgz
    curl -fL --retry 3 --retry-all-errors -sS -o "$ort" \
      "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/$ort_name.tgz"
  fi
  check "$ort" "$ort_sum"
  tar -xzf "$ort" -C "$tmp"
  cp "$tmp/$ort_name/lib/libonnxruntime.1.32.0.dylib" "$contents/Frameworks/libonnxruntime.dylib"
  cp "$tmp/$ort_name/LICENSE" "$licenses/LICENSE-onnxruntime.txt"
  cp "$tmp/$ort_name/ThirdPartyNotices.txt" "$licenses/NOTICE-onnxruntime.txt"
fi
cp "$root/../LICENSE" "$licenses/LICENSE.txt"
cp "$root/live-dictation/assets/fonts/OFL.txt" "$licenses/OFL-golos-text.txt"
cp "$root/text-cleanup/src/terms/common-words.NOTICE" "$licenses/NOTICE-common-words.txt"
cp -R "$engine/licenses" "$licenses/engine"
# The licences of the Rust libraries: who made what, then each text once.
cargo "+$rust" metadata --locked --format-version 1 --features speech-core/transcribe-cpp \
  --filter-platform "$(uname -m | sed s/arm64/aarch64/)-apple-darwin" \
  --manifest-path "$root/Cargo.toml" >"$tmp/packages.json"
/usr/bin/python3 -I - "$tmp/packages.json" "$licenses" <<'PYTHON'
import json, pathlib, re, shutil, sys

packages = json.load(open(sys.argv[1], encoding="utf-8"))["packages"]
licenses = pathlib.Path(sys.argv[2])
cpp = next(p for p in packages if p["name"] == "transcribe-cpp-sys")
cpp = pathlib.Path(cpp["manifest_path"]).parent
shutil.copy(cpp / "LICENSE", licenses / "LICENSE-transcribe-cpp.txt")
shutil.copy(cpp / "THIRD-PARTY-LICENSES.md", licenses / "NOTICE-transcribe-cpp.md")
notice, texts = ["kwisprx contains these libraries.\n"], {}
libraries = (p for p in packages if p["source"])
for library in sorted(libraries, key=lambda p: (p["name"], p["version"])):
    name = f'{library["name"]} {library["version"]}'
    authors = ", ".join(library["authors"])
    notice.append(f'{name}: {library["license"]}; {authors} {library["repository"] or ""}')
    for file in sorted(pathlib.Path(library["manifest_path"]).parent.iterdir()):
        if file.is_file() and re.match("(LICEN[CS]E|COPYING|COPYRIGHT|NOTICE|UNLICENSE)", file.name, re.I):
            text = file.read_text("utf-8", "replace").replace("\r\n", "\n").strip()
            texts.setdefault(text, []).append(name)
for text, names in texts.items():
    notice.append(f'\n{"=" * 80}\n{", ".join(names)}\n\n{text}')
(licenses / "NOTICE-rust-libraries.txt").write_text("\n".join(notice) + "\n", "utf-8")
PYTHON

# The icon in every size, drawn by the system itself.
osascript -l JavaScript - "$root/live-dictation/assets/kwisprx.svg" "$tmp/icon.iconset" >/dev/null <<'JS'
ObjC.import('AppKit');
function run([svg, folder]) {
  const image = $.NSImage.alloc.initWithContentsOfFile(svg);
  for (const points of [16, 32, 128, 256, 512]) {
    for (const scale of [1, 2]) {
      const size = points * scale;
      const bitmap = $.NSBitmapImageRep.alloc
        .initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
          null, size, size, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0);
      $.NSGraphicsContext.setCurrentContext($.NSGraphicsContext.graphicsContextWithBitmapImageRep(bitmap));
      image.drawInRect($.NSMakeRect(0, 0, size, size));
      const png = bitmap.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $());
      const name = `icon_${points}x${points}${scale === 2 ? '@2x' : ''}.png`;
      if (!png.writeToFileAtomically(`${folder}/${name}`, true)) throw new Error(name);
    }
  }
}
JS
iconutil -c icns -o "$contents/Resources/kwisprx.icns" "$tmp/icon.iconset"

cat >"$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>$id</string>
	<key>CFBundleName</key>
	<string>kwisprx</string>
	<key>CFBundleExecutable</key>
	<string>kwisprx</string>
	<key>CFBundleIconFile</key>
	<string>kwisprx</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleShortVersionString</key>
	<string>$(cat "$root/../VERSION")</string>
	<key>CFBundleVersion</key>
	<string>$(cat "$root/../VERSION")</string>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleLocalizations</key>
	<array>
		<string>en</string>
		<string>ru</string>
	</array>
	<key>LSMinimumSystemVersion</key>
	<string>$MACOSX_DEPLOYMENT_TARGET</string>
	<key>LSUIElement</key>
	<true/>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSMicrophoneUsageDescription</key>
	<string>kwisprx turns what you say into text while you hold its key.</string>
</dict>
</plist>
PLIST
mkdir "$contents/Resources/ru.lproj" "$contents/Resources/en.lproj"
echo '"NSMicrophoneUsageDescription" = "kwisprx превращает речь в текст, пока вы держите его клавишу.";' \
  >"$contents/Resources/ru.lproj/InfoPlist.strings"
echo '"NSMicrophoneUsageDescription" = "kwisprx turns what you say into text while you hold its key.";' \
  >"$contents/Resources/en.lproj/InfoPlist.strings"

strip -x "$contents/MacOS/"*
# From the inside out: the signature of the app covers the others.
codesign --force --sign - "$contents/Frameworks/"*.dylib
codesign --force --sign - --identifier "$id.engine" "$contents/MacOS/kwisprx-engine"
codesign --force --sign - "$stage"
codesign --verify --strict --deep "$stage"

if [[ -n $package ]]; then
  if grep -rlF "$HOME/" "$stage"; then
    echo "these files name your home folder: nothing was packaged" >&2
    exit 1
  fi
  rm -f "$package"
  ditto -c -k --keepParent "$stage" "$package"
  echo "wrote $package"
  exit 0
fi

mkdir -p "$HOME/Applications"
rm -rf "${app:?}"
ditto "$stage" "$app"
if [[ -n $model ]]; then
  mkdir -p "$data/model"
  for name in "${parts[@]}"; do
    cp "$model/$name" "$data/model/$name"
  done
fi
echo "installed; start \"kwisprx\" from Launchpad or with: open $app"
