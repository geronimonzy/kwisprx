# Building and testing

The code is a Cargo workspace in [`realtime/`](../realtime): the app
([`live-dictation`](../realtime/live-dictation)), the recognition library and engine process
([`speech-core`](../realtime/speech-core/README.md)) and the text cleanup
([`text-cleanup`](../realtime/text-cleanup/README.md)). `scripts/check.sh` runs every check in Podman.
GitHub runs none.

## Linux

```bash
cd realtime
./build-in-podman.sh                                   # release build of the app
./build-in-podman.sh build --release -p speech-core --features transcribe-cpp --bin kwisprx-engine
./build-in-podman.sh test --release --features speech-core/transcribe-cpp
./build-in-podman.sh fmt --check
./build-in-podman.sh clippy --release --all-targets --features speech-core/transcribe-cpp -- -D warnings
```

The speech engine is not compiled: `scripts/fetch-engine.sh` downloads the official build of
transcribe.cpp, checks its SHA-256, and cargo links to it through `TRANSCRIBE_DIR`. Without that
variable cargo builds it from source, which needs CMake.

The cache is `~/.cache/kwisprx-build`; `IMAGE=` reuses an existing Arch image with Rust and
the packages from `Containerfile`; `JOBS=` defaults to 10. Versions are pinned in
`realtime/Cargo.lock` (`gpui` 0.3.0, `ksni` 0.3.9, `ort` 2.0.0-rc.15).

## Windows

`realtime\scripts\setup-dev.ps1` builds and installs; its head describes the options, `-Package` for a
zip among them. The tests need no Podman:

```powershell
cd realtime
cargo +1.100.1 test --locked
cargo +1.100.1 clippy --locked --all-targets -- -D warnings
```

## macOS

`realtime/scripts/setup-dev-mac.sh` builds and installs `kwisprx.app`; its head describes the options,
`--package` for a zip among them. All of Xcode is not needed: the command line tools are enough. The tests:

```bash
cd realtime
scripts/fetch-engine.sh target/ready-engine
cargo +1.100.1 test --locked
cargo +1.100.1 clippy --locked --all-targets -- -D warnings
TRANSCRIBE_DIR=$PWD/target/ready-engine cargo +1.100.1 test --locked --features speech-core/transcribe-cpp
```

A program run from a terminal uses the permissions of the terminal, not its own.

The workflow [“Mac app”](../.github/workflows/mac-app.yml) builds the zips for Apple silicon and for Intel on
Macs of GitHub. It recognizes synthetic speech with each and opens the app before it gives the zip out as
an artifact of the run. Start it from the Actions tab; a change of the build starts it too.

## Models

[`catalog.json`](../realtime/live-dictation/catalog.json) pins every model by revision, size and SHA-256.
`speaks` lists the languages of a model; an empty list means nearly all. The models suggested for a
language are in [`spoken.rs`](../realtime/live-dictation/src/spoken.rs).

## A second copy

- `KWISPRX_INSTANCE=name` gives a second copy its own lock, socket, hotkey component,
  app id and autostart entry, for testing next to the installed one.
  `KWISPRX_THEME=light|dark` and `KWISPRX_MOTION=reduce` override the setting and the system.

## Overlay notes

Seen on CachyOS, Plasma 6.8, with an RTX 3080 Ti and a built-in Raphael GPU.

- Layer-shell overlay, click-through and no keyboard focus work with stock GPUI.
- GPUI picks the compositor's GPU (the iGPU here).
- Lifting Ctrl+Shift before the main key can make autorepeat match a bare binding, which then
  gets a release without a press. Such releases are ignored.
- A modifier-only binding reports press and release together, so it cannot be held.
