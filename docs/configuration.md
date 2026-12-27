# The settings file

Everything a user needs is in the settings window; this is for the rest. It is
`~/.config/kwisprx/settings.toml`, on Windows `%APPDATA%\kwisprx\settings.toml`,
on macOS `~/Library/Application Support/kwisprx/settings.toml`, or the one given with
`--config FILE`. The file is optional and so is every key. `threads`, paths, `device`,
`gpu_id` and `max_seconds` are set in the file only and need a restart. Edits are read when
the window is opened or focused. `config.env` of the older Kwispr is never written; its API settings
are read to offer taking them over.

| Key | Default | Meaning |
| --- | --- | --- |
| `hotkey` | `"F9"` | Letter, digit, ASCII punctuation, `F1`..`F35`, `Space`, `Pause`, `ScrollLock`, `Insert`, `Home`, `End`, `PageUp`, `PageDown`, `Menu`, `Print` or a punctuation name (`Plus`, `Period`, ...), with `Ctrl+`, `Shift+`, `Alt+`, `Meta+`. |
| `mode` | `"hold"` | `"hold"`, or `"toggle"`: press to start, press again to stop. |
| `audio_device` | `""` | PulseAudio source name (`pactl list short sources`); empty is the default. On macOS the UID of the device. |
| `stop_delay_ms` | `300` | Recording continues this long after release, so endings are not cut. |
| `quiet_percent` | `0` | How much [quieter other sounds are](guide.md#dictating) while recording, 0..100; 0 leaves them alone. |
| `max_seconds` | `300` | On reaching it the dictation is finished and pasted. |
| `paste` | `"shift-insert"`, on Windows `"ctrl-v"`, on macOS `"cmd-v"` | `"shift-insert"`, `"ctrl-v"`, `"ctrl-shift-v"` (terminals) or `"none"` (clipboard only). On macOS `"cmd-v"` or `"none"`. Keys of another system count as the default. |
| `fillers` | `true` | Remove filler words. |
| `profanity` | `"off"` | `"off"`, `"remove"` or `"mask"`. |
| `english_terms` | `true` | Write builtin developer terms in Latin ([text-cleanup](../realtime/text-cleanup/README.md)). |
| `words` | `[]` | Own words, `{ written, heard = [..] }`; they apply with `english_terms` off too. |
| `interface` | `"en"` | The language of the app: `"en"` or `"ru"`. |
| `theme` | `"system"` | The settings window: `"system"`, `"light"` or `"dark"`. |
| `language` | `"en"` | The language you speak, as ISO 639-1; `"auto"` is several. |
| `model` | `"nemotron-3.5-asr-streaming-0.6b"` | Catalogue id; the window sets it. |
| `refine` | `false` | The [second pass](guide.md#second-pass). |
| `compute` | `""` | [Where models run](guide.md#where-models-run); the window writes it. |
| `api` | `false` | The local URL; the window writes it. |
| `api_port` | `19660` | Its port; the window writes it. |
| `api_lan` | `false` | The URL is open to the local network; the window writes it. |
| `api_key` | `""` | The key for it; the window makes it. `--print-config` hides it. |
| `mcp` | `false` | MCP for AI agents; the window writes it. |
| `history` | `true` | Recognized texts are [kept for 30 days](guide.md#history). |
| `file_model` | `""` | The model for [files](guide.md#audio-and-video-files); empty is the one that answers other programs. |
| `file_speakers` | `false` | Files are split by who speaks. |
| `file_people` | `0` | How many people a file has; 0 leaves it to the model. |
| `auto_update` | | Ignored; older files have it. |
| `models_directory` | `~/.local/share/kwisprx/models` | GGUF models. |
| `engine` | `""` | `kwisprx-engine`; empty is the one beside the app. |
| `model_directory` | `~/.local/share/kwisprx/model` | GigaAM-v4. |
| `model_family` | `"gigaam-v4-rnnt"` | |
| `ort_library` | `~/.local/share/kwisprx/lib/libonnxruntime.so` | |
| `threads` | `4` | 1..8, for the main network. |
| `device` | `"cpu"` | Unused, kept so that older files load; `compute` decides. |
| `gpu_id` | `""` | PCI device id for drawing the overlay, such as `"0x2208"`. |

The paths are those of Linux; [on Windows](guide.md#windows) they are under `%LOCALAPPDATA%`,
[on macOS](guide.md#macos) under `~/Library/Application Support`.

## The `[remote]` table

Recognition [through a server](server.md); the window writes all of these.

| Key | Default | Meaning |
| --- | --- | --- |
| `enabled` | `false` | Dictation goes to the server. |
| `fallback` | `false` | If the server does not answer, this computer transcribes. |
| `live` | `false` | The server is kwisprx: show its text while the key is held. |
| `kind` | `"openai-transcriptions"` | Or `"openrouter-chat"`. |
| `url` | OpenAI's | The full address, such as `https://HOST/v1/audio/transcriptions`, not only `/v1`. |
| `model` | `"whisper-1"` | |
| `api_key` | `""` | `--print-config` hides it. |
| `language` | `""` | ISO 639-1; empty lets the server decide. whisper.cpp's server needs `"auto"` for that: with an empty one it uses its `-l` option. |
| `whisper_prompt`, `chat_prompt`, `vocabulary` | `""` | Hints for the model. |

A few more keys come only from “Import from Kwispr”.
