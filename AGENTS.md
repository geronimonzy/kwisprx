# Agent instructions for kwisprx

- `origin` is `geronimonzy/kwisprx`, a fork of `blockedby/kwispr`. Do not push or open pull requests upstream.
- Everything is in `realtime/`; read [its AGENTS.md](realtime/AGENTS.md) first. The code outside it only builds and checks it.
- User documentation is in `docs/`, one page per topic. Change it with the behaviour it describes.
- Use a git worktree per task. Name branches `feat/…`, `fix/…`, `docs/…`.
- The repository is public: no keys, recordings, personal data, private host names, model weights or binaries.
- User settings are in `~/.config/kwisprx/`, which can hold API keys. Do not print, copy or commit them.
- `scripts/check.sh` runs every check, in Podman. GitHub runs none.
- Report the commands you ran, their results, and what was not tested.
