# Agent instructions for `realtime/`

`kwispr-live`, the live dictation app for Windows and for KDE Plasma on Wayland, in a Cargo workspace of its own. The root `AGENTS.md` applies too.

| Crate | What it is |
|---|---|
| `speech-core` | One streaming interface for all models, and the `kwispr-engine` child process for GGUF models. Read its [README](speech-core/README.md) |
| `text-cleanup` | Fillers, profanity and English terms. Read its [README](text-cleanup/README.md) |
| `live-dictation` | The app: overlay, hotkey, tray, settings, models, pasting. Its documentation is in [`docs/`](../docs) |

- Keep the two libraries free of desktop and UI code.
- Every text the user sees is written in English and Russian side by side with `tr` or `trf!` (`live-dictation/src/lang.rs`). English is the default, and the tests expect it.
- Windows twins of a module are in `live-dictation/src/win/`.
- `transcribe-cpp` comes from crates.io and links to the official build that `scripts/fetch-engine.sh` downloads.
- `live-dictation/catalog.json` is this app's own catalogue. Pin every model by revision, size and SHA-256. The GGUF models folder is shared with the older Kwispr, so never change or delete files there from tests.
- Users never see the config file: every setting belongs in the settings window, and older configs must keep loading. A new one goes into `docs/configuration.md` too.

## Checks

GitHub does not run these by itself. Run all of them before committing, or `scripts/check.sh` from the root, which does the same:

```bash
cd realtime
./build-in-podman.sh test --locked
./build-in-podman.sh test --locked --features speech-core/transcribe-cpp
./build-in-podman.sh clippy --locked --all-targets -- -D warnings
./build-in-podman.sh clippy --locked --all-targets --features speech-core/transcribe-cpp -- -D warnings
./build-in-podman.sh fmt --check
```

Parallel builds need separate caches: set `KWISPR_GPUI_CACHE` to another directory.

## Testing on someone's desktop

- Never record the real microphone. Use public or synthetic audio through a null sink or `--wav`.
- Do not change the default audio devices or other global shortcuts, and remove test sinks afterwards.
- `scripts/setup-dev.sh` replaces the installed app. Run it, or restart a running app, only when asked.
