# Other programs and AI agents

The running app can turn sound into text for other programs, through a
[local URL](#the-local-url), and for [AI agents](#ai-agents-mcp).

## The local URL

The page “Access for programs”, opened from “More settings” → “App” (which shows what is on), has two
independent switches, both off by default: the local URL and MCP for AI agents. Both apply at
once.

“Local URL” is an OpenAI-compatible API at `http://127.0.0.1:19660/v1`, on this computer
only. The port can be changed on the page (1024–65535). A busy port is refused with a free one
offered, and the old address keeps working; programs already set up need the new address. The
page also shows which model answers.

Access is “This computer only” by default. “Local network” listens on
all IPv4 addresses, so that a phone or another computer can use the URL:

- Requests from other addresses need `Authorization: Bearer KEY`, which OpenAI clients send
  as the API key. The key is made when the network is first chosen; the page shows it, copies
  it and replaces it. Requests to `127.0.0.1` still need none, and this is told by the address
  of the connection, not by a header. A request to the computer's network address needs the
  key even from the computer itself.
- The page lists the addresses of network cards (and Tailscale), not those of containers,
  virtual machines or other tunnels. `Host` must be the address the request came to.
- **The connection is not encrypted**, and anyone on the network who has the key can send
  recordings. Use it on a network you trust. A firewall may block the port; the app does not
  touch it.
- The key is kept in the config file, which only its owner can read then.

MCP stays on this computer whatever is chosen.

```bash
curl http://127.0.0.1:19660/v1/audio/transcriptions -F file=@speech.ogg -F response_format=text
```

```python
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:19660/v1", api_key="local")  # not checked locally
with open("speech.wav", "rb") as audio:
    print(client.audio.transcriptions.create(model="whisper-1", file=audio).text)
```

| Request | Answer |
|---|---|
| `POST /v1/audio/transcriptions` | multipart `file`; optional `model`, `language`, `response_format` (`json`, `text`). Other fields, `prompt` among them, are ignored; streaming is refused |
| `GET /v1/models` | the installed models, the default first |
| `GET /v1/live` | text during speech, for [kwisprx itself](server.md#your-own-server) |
| `GET /health` | `{"status":"ok"}` |

- The default model is the full GigaAM-v4 when installed, otherwise the one chosen in the app.
  `whisper-1`, `gpt-4o-transcribe`, `gpt-4o-mini-transcribe` and `default` mean it too. Nothing
  is ever downloaded for a request.
- The text gets the same cleanup and words as a dictation.
- 16-bit WAV is read directly; other formats need `ffmpeg`. A recording is at most 30 minutes
  and a request 100 MB. A long one is recognized in pieces cut at quiet places.
- Dictation goes first: requests wait while one runs. The service keeps a model of its own,
  unloaded after 5 idle minutes. Four requests at once; the next gets `429`.
- Web pages are refused (`Origin`, `Host`, no CORS headers). On this computer there is no key: any program or
  user of it can connect. Neither audio nor text is kept or logged.

If “Through an API” is chosen, requests are recognized [through the API](server.md#through-an-api) unless
they name a local model, and the page says that recordings go to its address.

## AI agents (MCP)

`kwisprx mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server on
stdin and stdout, so that Claude Code, Codex, T3 Code and other agents can turn audio files
into text. It is a client of the running app over a private socket,
`$XDG_RUNTIME_DIR/kwisprx-mcp.sock`, which only this user can open (on macOS
`~/Library/Application Support/kwisprx/run/kwisprx-mcp.sock`): “MCP for AI agents”
must be on. When the app cannot be reached, the agent is told whether it is closed, running
with that switch off, or silent. The URL switch and port do not matter to it. It needs no display, loads no model,
logs nothing and never starts the app or touches the microphone.

The MCP card has a tab for Claude Code, Codex and any other program. For the first two, if
installed, “Connect” and “Disconnect” change them through their own command lines at user
scope; an entry named `kwisprx` that runs something else is replaced only after a confirmation.
If it runs this program with wrong arguments, the page names them.
Sessions already open need a restart. The states are asked for when the page opens.

Each tab also shows what to paste, and a click on the block copies it: a terminal command,
with the path from `~` when the program is under the home directory, or the JSON with the full
path. The addresses and the key of the local URL are copied the same way.

Claude Code:

```bash
claude mcp add --scope user kwisprx -- ~/.local/share/kwisprx/bin/kwisprx mcp
```

Other clients, in their JSON config (write the full path, `~` is usually not expanded):

```json
{
  "mcpServers": {
    "kwisprx": {
      "command": "/home/YOU/.local/share/kwisprx/bin/kwisprx",
      "args": ["mcp"]
    }
  }
}
```

| Tool | Does |
|---|---|
| `transcribe_audio` | `path` (absolute), optional `model` and `language`; returns the text |
| `list_models` | the installed models and the default |

- With `ffmpeg` a file of any length and size, video included, is decoded and sent in
  5-minute parts cut at quiet places; without it only 16-bit WAV up to 30 minutes and 100 MB
  is taken. A damaged file is refused or its transcript carries a warning.
- A long file takes minutes. Progress is reported to clients that ask for it; a client with a
  short tool timeout (`tool_timeout_sec` in Codex) may need a longer one.
- The protocol revisions 2024-11-05 to 2025-11-25 (with `initialize`) and 2026-07-28 are
  served.
