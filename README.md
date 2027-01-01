# kwisprx

Voice dictation for Windows, macOS and Linux. Hold a key and speak: the text appears in a corner of the
screen while you talk. Release the key and it is pasted where the cursor is.

- **On your computer.** Speech is recognized locally and works without the internet, unless you
  choose [another computer or a server](#one-computer-listens-another-recognizes).
- **In your language.** Choose the one you speak and the app suggests models for it: 24 languages,
  or several at once. The app itself is in English and Russian.
- **Cleaned up.** Filler words go, swearing can be removed or masked, and your own words are
  spelled your way. The cleanup knows English and Russian; other languages are pasted as recognized.
- **Also** audio and video files to text, a 30-day history, a local OpenAI-compatible URL and an MCP
  server for AI agents. All of these except the history are off until you use them.

## Models

The first start asks for a language and offers the models for it. The download runs in the app.

| You speak | Suggested | Text | Download |
| --- | --- | --- | --- |
| English and most European languages | Nemotron 3.5 Streaming | while you speak | 751 MB |
| | Parakeet TDT v3 | after you release the key | 740 MB |
| | Whisper large-v3-turbo | after you release the key, best with a graphics card | 886 MB |
| Russian | GigaAM-v4 | while you speak | 252 MB |
| Russian, on a Mac with an Intel processor | Nemotron 3.5 Streaming | while you speak | 751 MB |
| | GigaAM-v4 full | after you release the key | 255 MB |
| Arabic, Chinese, Hindi, Japanese, Korean, Turkish, Vietnamese | Nemotron, Whisper or Qwen3-ASR | | 0.8–1.5 GB |

A small check on English recordings (Mini LibriSpeech, processor only, Core i9-9900KF): Nemotron got
about 3 % of the words wrong and Parakeet 2 % in 111 s of speech; Whisper 1 % in 37 s, but it needed
about 11 s for each phrase where the other two needed less than one.

## Install

### Windows

Download the newest zip from the
[releases](https://github.com/geronimonzy/kwisprx/releases), unpack it anywhere and run
`kwisprx\bin\kwisprx.exe` (in release 1.5.1 still `kwispr-live\bin\kwispr-live.exe`). It is not signed, so Windows may warn about an unknown publisher.

To build it yourself, you need [rustup](https://rustup.rs) and Visual Studio or its
build tools with C++:

```powershell
rustup toolchain install 1.100.1
powershell -ExecutionPolicy Bypass -File realtime\scripts\setup-dev.ps1
```

It installs into `%LOCALAPPDATA%\kwisprx` and adds "kwisprx" to the Start menu. Settings are in
`%APPDATA%\kwisprx\settings.toml`. Models run on a graphics card if there is one: the speech engine,
[transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), is downloaded ready-built with a
pinned checksum. `-Package FILE.zip` writes a folder that runs on another computer instead of installing.

### macOS

macOS 14 or newer. There is no ready download yet: build it with [rustup](https://rustup.rs) and
Apple's command line tools.

```bash
xcode-select --install
rustup toolchain install 1.100.1
realtime/scripts/setup-dev-mac.sh
```

It puts `kwisprx.app` into the `Applications` folder of your home folder. The icon is in the menu bar;
there is none in the Dock. macOS asks for two permissions: the
[microphone](docs/guide.md#macos), at the first dictation, and Accessibility, so that the text can be
pasted; the settings window has the button for it. `--package FILE.zip` writes a zip for another Mac
with the same kind of processor.

On Apple silicon everything works, models run on its graphics. **On a Mac with an Intel processor**
GigaAM-v4 with text while you speak and the recognition of voices are not available, because ONNX Runtime
is no longer made for it. The other models run on the processor, or
[another computer](#one-computer-listens-another-recognizes) recognizes.

### Linux

It needs Wayland and was written for KDE Plasma 6. Recording needs `parec` and `pactl` (`libpulse`),
pasting needs `ydotool` with its daemon.

```bash
realtime/scripts/setup-dev.sh
```

It builds in Podman if that is installed, otherwise with this computer's cargo (the Arch packages it
needs are in [realtime/Containerfile](realtime/Containerfile)), and installs into
`~/.local/share/kwisprx`.

**Hyprland** has not been tried yet. KDE's global shortcut service is missing there, so bind the key in
Hyprland to `~/.local/share/kwisprx/bin/kwisprx ctl start`, `ctl stop` and `ctl cancel`.

## Use

Hold `F9` (on a Mac keyboard `fn`+`F9`) and speak. The settings window, opened from the tray icon, changes the key, the language,
the microphone, how text is pasted and everything else. Files of other formats than WAV need
`ffmpeg`.

## One computer listens, another recognizes

The app and the recognition can be on different computers, for instance a laptop and the one with
the graphics card, connected over [Tailscale](https://tailscale.com). On the second one run, from the
`bin` folder of the installed app (on macOS `kwisprx.app/Contents/MacOS`):

```
kwisprx serve
```

and enter its address and key in the first one's settings under “Through an API”. The text still
appears while you speak. [Your own server](docs/server.md#your-own-server) has the details. This is
newer than release 1.5.1: until the next one, build it yourself.

Any [OpenAI-compatible server](docs/server.md#through-an-api), such as whisper.cpp's, works too, with
the text after you release the key.

## Documentation

- [Using kwisprx](docs/guide.md): dictation, models, files, history, removing it
- [Recognizing on another computer](docs/server.md)
- [Other programs and AI agents](docs/integrations.md): the local URL and MCP
- [The settings file](docs/configuration.md)
- [GigaAM-v4 on an NVIDIA card](docs/nvidia.md)
- [Building and testing](docs/development.md)

## Origin

A fork of [blockedby/kwispr](https://github.com/blockedby/kwispr) cut down to its live app
(Rust and GPUI). The shell script, the KDE tray app, the separate speech server, meeting recording,
the updater and the release packages of upstream are gone.

GigaAM-v4 is made from the [official weights](https://github.com/salute-developers/GigaAM) (MIT) by
[`export-gigaam.py`](realtime/scripts/export-gigaam.py).

The code that runs GigaAM-v4 is a port from LocalCaptions, used with permission.

## License

[MIT](LICENSE)
