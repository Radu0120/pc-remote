# pc-remote

Controlling a Windows PC from a phone over Tailscale. Open source (MIT); `README.md` is the user-facing doc
(install, configuration, security). These CLAUDE.md files are developer notes.

- `web/`: one Rust program, `web/server/` → `pc-remote.exe`: the server (http://127.0.0.1:7070, phone:
  https://<pc>.<tailnet>.ts.net/) that serves the PC Remote page and `/api`, a tray icon, a PC window (setup and
  status: Tailscale, devices allowed to control, apps, start with Windows, updates). The page:
  start/stop/open the PC's localhost apps, plus buttons for the scripts below (shut down, restart, lock, quit
  Discord/Steam). Details, roles and the security model: `web/CLAUDE.md`.
- `app/`: the Android app, native Jetpack Compose (replaced the Capacitor shell 2026-12-15). It talks to the
  same `/api`; the page and the app are two remotes to keep in step. Details: `app/CLAUDE.md`.
- `web/installer/pc-remote.iss`: the Inno Setup installer (per user, the user picks the folder; this PC:
  `D:\Apps\PC Remote\`, exe + config.json + scripts\ + logs\). The app updates itself from GitHub releases.
  Releases: pushing a `v*` tag runs `.github/workflows/release.yml` (`pc-remote-setup-<ver>.exe` + APK +
  SHA256SUMS.txt).
- `web/config.example.json` is the template written on first start; the user's `config.json` lives in the install
  folder (an old `web/config.json` is gitignored).
- `scripts/`: the actions themselves. The web page runs them; an AI agent with access to the PC can too.

Run with: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\<name>.ps1` (the installed copies are in
the install folder's `scripts\`, written from the exe's embedded ones).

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
