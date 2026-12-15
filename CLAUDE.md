# pc-remote

Controlling a Windows PC from a phone over Tailscale. Open source (MIT); `README.md` is the user-facing doc
(install, configuration, security). These CLAUDE.md files are developer notes.

- `web/`: the PC Remote page (http://127.0.0.1:7070, phone: https://<pc>.<tailnet>.ts.net/).
  Start/stop/open the PC's localhost apps, plus buttons for the scripts below (shut down, restart,
  lock, quit Discord/Steam). Details and the security model: `web/CLAUDE.md`.
- `app/`: the Android app, native Jetpack Compose (replaced the Capacitor shell 2026-12-15). It talks to the
  same `/api`; the page and the app are two UIs to keep in step. Details: `app/CLAUDE.md`.
  The server is Rust (`web/server/`); `web/install-task.ps1` registers it as a scheduled task.
- `install.ps1`: the installer shipped in the release zip (checks Tailscale, writes `web/config.json`, asks which
  devices may control the PC, registers the task, opens the page; builds `web/server` when cargo is present).
  Releases: pushing a `v*` tag runs `.github/workflows/release.yml` (Windows zip + APK).
- `web/config.json` is the user's own config and is gitignored; `web/config.example.json` is the template.
- `scripts/`: the actions themselves. The web page runs them; an AI agent with access to the PC can too.

Run with: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\<name>.ps1`

| Request | Script | Options |
|---|---|---|
| Quit Discord | `scripts\quit-discord.ps1` | `-DryRun` |
| Quit Steam | `scripts\quit-steam.ps1` | `-DryRun` |
| Quit any app | `scripts\quit-app.ps1 -Name <process>` (or `-Id "pid,pid"`) | `-GraceSeconds 10`, `-DryRun` |
| Lock the PC | `scripts\lock-pc.ps1` | |
| Shut down / restart | `scripts\shutdown-pc.ps1` | `-Restart`, `-DelaySeconds 30`, `-Cancel` |

## Rules for agents

- When the user asks for one of these actions, run the script and report its output.
- **Never run `shutdown-pc.ps1` to test it** (nor `lock-pc.ps1`). Run it only on an explicit request to
  shut down now. After running it, say that it can still be cancelled.
- Test the quit scripts with `-DryRun` only.
