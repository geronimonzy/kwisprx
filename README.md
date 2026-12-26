# kwisprx

Voice dictation for Windows and Linux. Hold a key and speak: the text appears in a corner of the
screen while you talk. Release the key and it is pasted where the cursor is.

- **On your computer.** Speech is recognized locally and works without the internet, unless you
  choose [your own server](#a-speech-server-of-your-own).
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
| Arabic, Chinese, Hindi, Japanese, Korean, Turkish, Vietnamese | Nemotron, Whisper or Qwen3-ASR | | 0.8–1.5 GB |

A small check on English recordings (Mini LibriSpeech, processor only, Core i9-9900KF): Nemotron got
about 3 % of the words wrong and Parakeet 2 % in 111 s of speech; Whisper 1 % in 37 s, but it needed
about 11 s for each phrase where the other two needed less than one.

## Install

### Windows

Download `kwispr-live-windows-x64.zip` from the
[releases](https://github.com/geronimonzy/kwisprx/releases), unpack it anywhere and run
`kwispr-live\bin\kwispr-live.exe`. It is not signed, so Windows may warn about an unknown publisher.

To build it yourself, you need [rustup](https://rustup.rs) and Visual Studio or its
build tools with C++:

```powershell
rustup toolchain install 1.100.1
powershell -ExecutionPolicy Bypass -File realtime\scripts\setup-dev.ps1
```

It installs into `%LOCALAPPDATA%\kwispr-live` and adds "Kwispr Live" to the Start menu. Settings are in
`%APPDATA%\kwispr\live.toml`. Models run on a graphics card if there is one: the speech engine,
[transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), is downloaded ready-built with a
pinned checksum. `-Package FILE.zip` writes a folder that runs on another computer instead of installing.

### Linux

It needs Wayland and was written for KDE Plasma 6. Recording needs `parec` and `pactl` (`libpulse`),
pasting needs `ydotool` with its daemon.

```bash
realtime/scripts/setup-dev.sh
```

It builds in Podman if that is installed, otherwise with this computer's cargo (the Arch packages it
needs are in [realtime/Containerfile](realtime/Containerfile)), and installs into
`~/.local/share/kwispr-live`.

**Hyprland** has not been tried yet. KDE's global shortcut service is missing there, so bind the key in
Hyprland to `~/.local/share/kwispr-live/bin/kwispr-live ctl start`, `ctl stop` and `ctl cancel`.

## Use

Hold `F9` and speak. The settings window, opened from the tray icon, changes the key, the language,
the microphone, how text is pasted and everything else. Files of other formats than WAV need
`ffmpeg`. [The app's documentation](realtime/live-dictation/README.md) covers the rest, removing it
included.

## A speech server of your own

kwisprx itself can be that server: run `kwispr-live serve` on one computer and dictate from the
others over Tailscale, with the text shown while you speak. See
[Your own server](realtime/live-dictation/README.md#your-own-server). Other servers work too:

Settings → Change → “Through an API” takes any OpenAI-compatible address, such as whisper.cpp's
server or a cloud service. In `live.toml` it looks like this:

```toml
[remote]
enabled = true
kind = "openai-transcriptions"
url = "https://HOST/v1/audio/transcriptions"
model = "whisper-large-v3-turbo"
language = "auto"
```

- `url` is the full address, not only `/v1`.
- `language = "auto"` is for whisper.cpp's server; with an empty one it uses its `-l` option.
- With a model that shows text while you speak installed too, you see its text while you speak and the
  server's text is pasted.

## Origin

A fork of [blockedby/kwispr](https://github.com/blockedby/kwispr) cut down to its live app, Kwispr Live
(Rust and GPUI). The shell script, the KDE tray app, the separate speech server, meeting recording,
the updater and the release packages of upstream are gone.

GigaAM-v4 is made from the [official weights](https://github.com/salute-developers/GigaAM) (MIT) by
[`export-gigaam.py`](realtime/scripts/export-gigaam.py).

The code that runs GigaAM-v4 is a port from LocalCaptions, used with permission.

## License

[MIT](LICENSE)
