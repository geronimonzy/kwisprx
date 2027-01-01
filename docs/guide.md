# Using kwisprx

Everything the app does on the computer you dictate on. Paths and shortcuts are those of Linux;
[on Windows](#windows) and [on macOS](#macos) some differ.

- [Dictating](#dictating) · [Settings window](#settings-window) · [Tray](#tray) · [History](#history)
- [Models](#models) · [Where models run](#where-models-run) · [Second pass](#second-pass)
- [Audio and video files](#audio-and-video-files)
- [Linux](#linux) · [Windows](#windows) · [macOS](#macos) · [Command line](#command-line) · [Updates](#updates)

## Dictating

Hold the key (`F9` unless you change it) and speak: the text grows in an overlay in the bottom right
corner. Release it, and the cleaned text is pasted into the focused field.

- The microphone is open only while dictating.
- “Lower other sounds” lowers the volume of the default output while the microphone is open, by the
  chosen percent of what it is, and brings it back in a short ramp. It touches nothing when the
  output is silent or muted. A volume changed during the dictation stays as you set it. What
  was lowered is noted in `~/.local/state/kwisprx/quiet.json`, so a killed app puts it back at
  its next start. Sounds sent to another output keep their volume.
- A press while the previous dictation is still being finished is ignored (during the second
  pass it is not: see [there](#second-pass)).
- A hold shorter than 0.3 s with no recognized words is dropped.
- Pasting waits until Ctrl, Shift, Alt, Meta and AltGr are up, at most 5 s; after that the
  text is left in the clipboard.
- What was on the clipboard before is put back after the paste.
- “Could not paste” means the keys could not be sent or nothing read the clipboard after them, for
  example when no text field had focus. A program that accepts only the other paste shortcut
  looks the same: change the paste method in the settings.

## Settings window

One window, drawn without a system title bar: drag it by the top strip, resize it by its
edges, Esc or the cross closes it (the app stays in the tray). Tab, Shift+Tab, Space, Enter
and the arrows (menus, sliders) work everywhere.

The first view has only what a dictation needs:

- The hotkey as a keycap that sinks when the real key is pressed (click it to capture a new
  one), the mode, and the overlay typing a sample that goes through the same cleaner as your
  dictations. A dictation made while this window has the focus is shown there and pasted nowhere.
- “I speak”, the language you dictate in.
- “Microphone” (monitors of outputs are not listed), with a 5 s check that stores nothing.
- “Model”: the one in use. A click on it slides to the models page; the arrow or Esc returns.

Below are the ways to [files](#audio-and-video-files) (they can also be dropped anywhere on the
view), to the [history](#history) and to “More settings”, which carries a dot when something
switched on there does not work:

- Recording and pasting: the paste method, how long recording goes on after the release, and how
  much quieter other sounds are.
- Text: filler words, swearing, for Russian English terms in Latin, and “My words”: the user's
  own words, each with how to write it and, optionally, how it is heard, and a “Test” line that
  converts a typed phrase exactly as dictation would.
- Model: where models run and, with GigaAM-v4, the second pass.
- App: its language, its theme (as the system, light or dark), start at sign-in, and [access for programs](integrations.md).

Every choice applies at once, or right after the running dictation, and is saved. If the saved
settings cannot be read, the window says so and offers to reset them, keeping a `.bak` copy.

Captured keys need Ctrl, Alt or Meta unless they type nothing (`F1`..`F35`, `Pause`,
`ScrollLock`, `Insert`, `Menu`, `Print`); the paste combinations are refused.
A combination that another program owns never reaches the window: nothing happens. With the
default XKB layout `F13`..`F18` arrive as other keys (`XF86Tools`, `XF86Launch5`..`9`), so
they cannot be captured, and `hotkey = "F18"` in the file registers but never fires.

Unless a theme is chosen, the window follows the system's light or dark scheme. It follows the KDE animation speed (0 turns
motion off). The stage stops 3 s after the window loses focus.

The text fields are the app's own (GPUI has none): typing in any layout, composing, selection,
Ctrl+A/C/X/V, Shift+Insert, word jumps with Ctrl; no undo, no double-click word selection
and no context menu.

## Tray

The icon is a sound wave before a text cursor: plain when ready, coral while recording,
three dots while loading or finishing, an orange "!" on an error (details in the tooltip and
the first menu line). Plasma colours it for light and dark panels. A left click opens the
settings. The menu starts and finishes a dictation, cancels it, copies the last recognized text,
switches the model, filler removal and profanity handling, sends a recording to the API again after
a failure, opens the settings and quits.

## History

Every dictation and every file transcribed in the window is kept for 30 days, 5000 texts at most,
in `~/.local/state/kwisprx/history.jsonl`, which only its owner can read. A text is noted
before it is pasted, so one that did not reach its window can be copied from here. The page
“History” copies a text at a click, deletes one or all, and has the switch “Keep history”.
With the switch off nothing new is written, what is kept stays until it expires or is deleted, and
the tray can still copy the last text while the app runs. Requests of other programs and agents are
never kept.

## Models

“I speak” on the first view and on the models page picks the
language: the models suggested for it come first, the ones that do not know it are
folded away, and GGUF models are asked for it. “Several languages” leaves it to the model. After a
change of language an installed model that knows it takes over from one that does not.

| Model | Text | Download | Runs on |
| --- | --- | --- | --- |
| GigaAM-v4 (Russian and some English) | while speaking | 252 MB | processor, or a chosen [NVIDIA card](nvidia.md) |
| Nemotron 3.5 Streaming (28 languages) | while speaking | 751 MB | GPU or processor |
| Voxtral Realtime | while speaking | 3.3 GB | GPU, about 6 GB of its memory |
| GigaAM-v4 full (Russian and some English, the whole recording at once) | after release | 255 MB | GPU or processor |
| Parakeet TDT v3 (25 languages) | after release | 740 MB | GPU or processor |
| Whisper large-v3-turbo, Qwen3-ASR 1.7B | after release | 0.9–1.5 GB | GPU |
| thirteen more under “More models” | after release | 46 MB–1.2 GB | GPU |

- **Where.** GigaAM-v4 is in `~/.local/share/kwisprx/model`; GGUF files are in
  `~/.local/share/kwisprx/models` (`KWISPRX_MODEL_DIR`, `XDG_DATA_HOME`). Files already there are only read; each
  is hashed once. The ONNX and `ggml` models of older KWispr versions are a different format
  and are not listed as installed.
- **Downloading** starts only on a click, one at a time with a queue. It can be paused,
  cancelled, and continued after a broken connection or a restart. A model is installed only
  when every checksum matches. Proxy variables of the environment are used. GigaAM-v4 is
  made from the [official weights](https://github.com/salute-developers/GigaAM) by
  [`export-gigaam.py`](../realtime/scripts/export-gigaam.py) and taken out of its zip by byte ranges.
- **Removing** asks first and is not offered for the model in use.
- **Switching** loads the new model while the old one works and swaps between dictations. If
  both do not fit into the GPU's memory, the old one is unloaded first and the window says so.
  If loading fails, the old one stays. The choice is remembered; if that model is gone at
  start, the best installed one for the language is used, else the models page opens.
- **GPU.** GGUF models run in the child process `kwisprx-engine`, on the device
  [chosen](#where-models-run). Without Vulkan or the engine's libraries the app still starts
  and GigaAM-v4 works.
- **After-release models** show a small panel: “Listening” with the waveform, then “Transcribing”.
- **Threads.** The engine uses 2 threads on a GPU and 4 on the processor; with all of them a
  loaded machine slowed a 5 s phrase many times over, and the texts are the same.
  `KWISPRX_ENGINE_THREADS` overrides.

## Where models run

“Run models on” applies to every GGUF model, the second pass included: “Automatic” (the
default: a discrete GPU, else an integrated one, else the processor), each graphics card, or
the processor. The list comes from `kwisprx-engine --devices`. The live GigaAM-v4 is different,
[see its page](nvidia.md). The line under the setting says where the model in
use really runs, and why if that is not the chosen card.

A card is remembered by its UUID, PCI address and name, never by its index. If it is gone,
the choice is automatic until it returns at a later load, and stays saved. A chosen card that
has no room or fails to load is reported; the model stays where it was, and no other card is
taken for it. `KWISPRX_ENGINE_DEVICE=cpu`, meant for tests, keeps the engine on the processor
whatever the setting says.

Warm recognition after the release, median ms (Ryzen 7 7700, RTX 3080 Ti, its built-in
Raphael graphics, load about 8-12, 15-22 for Whisper on the processor):

| Model, speech | RTX 3080 Ti | Built-in graphics | Processor |
| --- | --- | --- | --- |
| GigaAM-v4 full, 5 s / 15 s | 52 / 138 | 160 / 503 | 143 / 396 |
| Whisper large-v3-turbo, 5 s / 15 s | 889 / 1025 | 6975 / 7366 | 5812 / 6019 |

## Second pass

“Refine the text after release” (off by default) shows the live GigaAM-v4 text while the key
is held and, on release, has the full GigaAM-v4 recognise the same audio again. The overlay
keeps the live text with “refining…”; the text is pasted once. It works with the live GigaAM-v4
only and needs the full one (255 MB, offered beside the switch). The full model is loaded in an
engine process of its own while the switch is on.

The live text is pasted instead when the full model fails or crashes, is still loading, takes
longer than 1 s + 0.05 s per second of speech (2 s + 0.15 s without a discrete GPU), returns nothing, or
returns under 70 % of the live words and at least two fewer. That last rule catches dropped
phrases, not misheard words. An empty live text pastes nothing and skips the second pass.
Pressing the key during the second pass pastes the live text of the previous phrase at once
and records the new one; cancelling then discards the phrase.

## Audio and video files

“Transcribe a file…” in the tray, “Transcribe a file” in the window, or
`kwisprx --transcribe FILE…`. Files come from the system dialog or by dropping them on the
page. They are transcribed one at a time with the model that answers other programs, or another
installed one; dictation goes first. A file with several sound tracks asks which (from 1).

Results are saved as TXT, Markdown, SRT and JSON into a folder of their own under
`kwisprx/Transcriptions` in the XDG documents folder; nothing is overwritten. The queue lives as
long as the app: it goes on with the window closed, and a retry continues where it stopped.
Needs `ffmpeg` and `ffprobe`.

Times are the model's own: words for GigaAM-v4 (both variants), tokens or words for Parakeet,
segments for Whisper. Qwen3-ASR, Voxtral and Canary give none, so their times are those of the
pieces of at most 20 s a recording is cut into.

“Separate speakers” tells up to eight speakers apart, with a helper model of 109 MB that
the page offers to download. A click on a name renames the speaker or gives the passage to
another one; two speakers of one name become one. TXT, Markdown, SRT and copying carry the
names. The saved files are rewritten with them, except one edited since, which keeps your text
while the new one goes beside it. A number of people can only merge speakers, never add one.

“Recognize in later files”, ticked for a named speaker, keeps the name and a numeric print of
the voice, never audio, in `voices.json` in the app's data directory (mode 0600). It needs a second
helper model of 18 MB. A match in a later file is only a suggestion, “This sounds like …”, which
reaches the saved files once accepted. “Remembered voices” forgets one or all of them. A saved
`transcript.json` can be opened again on the files page.

## Linux

It needs `parec` and `pactl` (PulseAudio or PipeWire), `ydotool` with `ydotoold` listening on
`/run/user/$UID/.ydotool_socket`, and KWin (KGlobalAccel, layer shell, `ext_data_control_v1`,
`org_kde_kwin_keystate` 5).

From a checkout, per user:

```bash
realtime/scripts/setup-dev.sh                        # or with /path/to/gigaam-v4 to copy it
~/.local/share/kwisprx/bin/kwisprx           # tray icon and hotkey, logs to stderr
```

The script builds in Podman if it is installed, otherwise with this computer's cargo, downloads
ONNX Runtime 1.32.0 (checked by SHA-256; `ORT_TGZ=file` skips the download) and installs:

- the app, `kwisprx-engine` with its libraries (`lib/engine`, the official build of
  transcribe.cpp), ONNX Runtime, the given model (checked by SHA-256) and the font licence
  into `~/.local/share/kwisprx`;
- the menu entry `~/.local/share/applications/io.github.geronimonzy.kwisprx.desktop` ("kwisprx") and
  its icon `~/.local/share/icons/hicolor/scalable/apps/kwisprx.svg`.

It may be run while the app runs: the files are renamed into place. The app, engine and
libraries it replaces are kept together in `~/.local/share/kwisprx/previous`; to go back:

```bash
cd ~/.local/share/kwisprx
rm -r lib/engine
cp -a --remove-destination previous/lib/. lib/
cp -a --remove-destination previous/bin/. bin/
```

It adds no systemd unit and no autostart. To remove everything:

```bash
kwisprx ctl quit
rm -r ~/.local/share/kwisprx          # with the models
rm -f ~/.local/share/applications/io.github.geronimonzy.kwisprx.desktop \
      ~/.local/share/icons/hicolor/scalable/apps/kwisprx.svg \
      ~/.config/autostart/io.github.geronimonzy.kwisprx.desktop ~/.config/kwisprx/settings.toml
```

Details of the clipboard and the hotkey:

- The clipboard is restored after the target has read the text, with every type it offered.
  One exception: from a Qt picture the three EPS renderings are not kept (each takes a second
  to produce; the PNG and other formats are). If something cannot be read within 2 s or the
  whole exceeds 64 MB, the clipboard keeps the dictated text and the log says why.
- The restored clipboard is served by kwisprx. After it quits, whether the content stays
  depends on Klipper.
- With `shift-insert` the primary selection gets the text too (some programs paste that one)
  and is restored the same way.
- Both the temporary and the restored contents carry `x-kde-passwordManagerHint`, so Klipper
  adds no history entries. Text left for a manual paste does not.
- KGlobalAccel grants an already used key to a second program, so the app asks first and
  shows that the key is taken by another program instead of taking it.
- `parec` delivers its first audio about 35-70 ms after the press.

## Windows

What differs from Linux:

- Everything is in `%LOCALAPPDATA%\kwisprx` (programs, models, state); settings are in
  `%APPDATA%\kwisprx\settings.toml`.
- Recording uses WASAPI, the key a keyboard hook, and pasting `SendInput` with `Ctrl+V` by default.
  None of `parec`, `pactl` and `ydotool` is needed.
- GigaAM-v4 on an NVIDIA card is Linux only; there it stays on the processor.
- To remove it: quit it from the tray, then delete `%LOCALAPPDATA%\kwisprx`, `settings.toml`
  and the "kwisprx" shortcut in the Start menu; turn off "Start at sign-in" first.

## macOS

`realtime/scripts/setup-dev-mac.sh` builds `kwisprx.app` and installs it into `~/Applications`; its head
describes the options. Opening the app shows the settings; later they are in the menu of the icon in
the menu bar.

**Permissions.** Both are in System Settings → Privacy & Security.

- *Microphone*: macOS asks at the first dictation or microphone test. Allow it and dictate again.
- *Accessibility*: needed to press `Cmd+V` for you. The settings window says when it is missing, and its
  button opens the page; turn on kwisprx there. Without it the text stays on the clipboard for you to
  paste.

The app is not signed by a known developer, so after every new build macOS takes it for another
program. If pasting stops although kwisprx is on in the list, remove it there with “−” and allow
it again.

**From a zip.** Unpack it, move `kwisprx.app` into an Applications folder and open it. macOS stops it the
first time: in System Settings → Privacy & Security, press “Open Anyway” and open it again.

What differs from Linux:

- `F9` and the other function keys work together with `fn`, unless “Use F1, F2, etc. keys as standard
  function keys” is on in System Settings → Keyboard. `Alt` is Option and `Meta` is Cmd. There are
  `F1`..`F20`; `Pause`, `ScrollLock` and `Print` do not exist.
- The text is pasted with `Cmd+V`; the other choice is the clipboard only. What was on the clipboard is put
  back with every type it had, and clipboard managers are asked to keep neither.
- Everything is in `~/Library/Application Support/kwisprx`: `settings.toml`, `models`, `model`, `state`.
- “Lower other sounds” does nothing with an output whose volume macOS cannot set, such as many
  HDMI screens.
- “Start at sign-in” writes `~/Library/LaunchAgents/io.github.geronimonzy.kwisprx.plist`.
- Files of other formats than WAV need `ffmpeg`: `brew install ffmpeg`.
- On Apple silicon GGUF models run on the graphics (Metal) and GigaAM-v4 on the processor. On an Intel Mac
  everything runs on the processor, and the live GigaAM-v4, its second pass and “Remembered voices”
  are not offered: ONNX Runtime is no longer made for it. For Russian the app suggests Nemotron,
  with the text while you speak, and GigaAM-v4 full, with the text after the release.
- The program for the command line is
  `~/Applications/kwisprx.app/Contents/MacOS/kwisprx`.
- To remove it: turn off “Start at sign-in”, quit it from its menu, then delete `~/Applications/kwisprx.app`
  and `~/Library/Application Support/kwisprx`, and remove it from both lists of permissions.

## Command line

```bash
kwisprx                 # run; if it already runs, open its settings
kwisprx --settings      # run and show the settings window (the menu entry)
kwisprx --background    # run; do nothing if it already runs (autostart)
kwisprx ctl start|stop|toggle|cancel|settings|quit
kwisprx --transcribe FILE...                            # add files to the queue
kwisprx serve           # recognize for other computers, see server.md
kwisprx mcp             # for AI agents, see integrations.md
kwisprx --print-config
kwisprx [--full-speed] [--model ID] --wav file.wav...   # 16 kHz mono PCM16
```

## Updates

Up to 1.5.1 the app was called Kwispr Live. At its first start kwisprx takes over the settings, the
history and the models of that one; the old folders stay and can be deleted: `kwispr-live` and
`kwispr/models` where programs keep data, and `kwispr/live.toml` where they keep settings. Turn on
"Start at sign-in" and connect AI agents again.

The app does not update itself: quit it and install the
new version over the old one, or from a checkout `git pull` and run the setup script again.
