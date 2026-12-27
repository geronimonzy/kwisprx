# Recognizing on another computer

The app can send the sound to a server instead of recognizing it itself: to
[your own](#your-own-server), which can show the text while you speak, or to
[any other](#through-an-api) that speaks the OpenAI API.

## Your own server

One computer can recognize for the others, for instance the one with the graphics card, over
[Tailscale](https://tailscale.com). On it, without a window or a screen:

```bash
kwispr-live serve --model nemotron-3.5-asr-streaming-0.6b
```

It downloads the model if it is not there, keeps it in memory, and prints its addresses and where
the key is; `--show-key` prints the key itself, which is made at the first start. `--port N`
changes the port (19660). Only Tailscale and the computer itself are listened to; `--lan` opens
it to the local network, where the connection is not encrypted. It uses the same `live.toml` and
models as the app, and [the same API](integrations.md#the-local-url).

On the computer you dictate on, open Models → “Through an API”, enter `NAME:19660` (the
Tailscale name or address) and the key, turn on “Show the text while you speak”, then “Turn on”.

- Sound goes to the server while the key is held, and text comes back at once. If the connection
  breaks, the whole recording is sent after the release, and if that fails too, it can be retried
  from the tray.
- Live text needs a live model on the server (GigaAM-v4, Nemotron, Voxtral) and an `http`
  address. With another model or server the text comes after the release.
- “If the API does not answer, transcribe on this computer” needs the local model to listen as
  well, so it shows the text then, not the server.
- A name is accepted only if it leads into Tailscale, so the key never goes elsewhere in plain text.
- One dictation is recognized at a time; another computer's waits for its turn.

To start it together with a Linux computer, put this into `~/.config/systemd/user/kwispr-server.service`,
then run `systemctl --user enable --now kwispr-server` and `loginctl enable-linger`:

```ini
[Service]
ExecStart=%h/.local/share/kwispr-live/bin/kwispr-live serve --model nemotron-3.5-asr-streaming-0.6b
Restart=on-failure
RestartSec=10

[Install]
WantedBy=default.target
```

The protocol of the live text is described at the head of
[`live.rs`](../realtime/live-dictation/src/live.rs).

## Through an API

The models page has “Through an API” next to the local models: a server recognizes the recording
after the release. Nothing goes there until it is chosen. Its page holds the kind
(OpenAI-compatible `/v1/audio/transcriptions`, or OpenRouter chat with audio input), address,
model, key, language, prompt and vocabulary, and “Test”, which sends a generated tone,
never the microphone.

- **Privacy.** While it is chosen, every recording goes to the address shown, and the overlay
  carries an “API” sign. The key stays in `live.toml` (mode 0600), is hidden by
  `--print-config`, and never follows a redirect. `http` is accepted only for this computer,
  private addresses and names of Tailscale. Proxy variables apply to `https` only, and certificates are checked
  against the bundled web roots, not the system store.
- **From the older Kwispr.** If its `config.env` has API settings, “Import from Kwispr” copies them
  on that click. The file is only read, and the choice of the API stays yours.
- **Failed requests.** Network errors, 408, 429 and 5xx are tried
  three times with pauses of 1 and 2 s; a wrong key or a bad request fails at once; a time-out
  (120 s) is not repeated.
- **Failures.** Nothing is pasted; the recording stays in memory and the tray offers
  “Retry the last recording”. The switch “If the API does not answer, transcribe on this computer”
  (off by default) pastes the local model's text instead; then the API gets 20 s plus half
  the length of the recording.
- With the chosen live model or GigaAM-v4 installed, live text is still shown while the key is held; the API's text
  is what gets pasted. Cleanup and your words apply to it.
- [Other programs](integrations.md) follow the choice: while it is “Through an API”, it
  is their default model, listed as `api` in `/v1/models`, and a request naming a local model
  runs locally. Otherwise only a request naming `api` goes there.
