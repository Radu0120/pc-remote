# PC Remote

Control your Windows PC from your phone, privately, over [Tailscale](https://tailscale.com/).

Shut it down, restart or lock it; quit programs that are hogging memory; run your own PowerShell scripts with one tap; start, stop and open the web apps your PC hosts on localhost. Use it from a native Android app or from a web page in any browser. Nothing is opened to the internet: only devices on your own tailnet can reach it, and only the ones you pick can press buttons.

<p align="center">
  <img src="docs/screenshots/app-dark.png" width="250" alt="The Android app in dark mode: PC name, CPU and memory, power buttons, quit-app tiles, commands and apps">
  &nbsp;
  <img src="docs/screenshots/app-light.png" width="250" alt="The Android app with the Sage theme in light mode">
  &nbsp;
  <img src="docs/screenshots/app-settings.png" width="250" alt="The app's settings: a list of PCs to switch between, four colour themes, and System, Light or Dark">
</p>
<p align="center"><sub>The Android app: dark, the Sage theme in light, and settings (several PCs, four themes).</sub></p>

<p align="center">
  <img src="docs/screenshots/web-light.png" width="250" alt="The PC Remote page in a phone browser, light mode">
  &nbsp;
  <img src="docs/screenshots/web-dark.png" width="250" alt="The same page in dark mode">
</p>
<p align="center"><sub>The web page in a phone browser, light and dark. Same buttons, one theme, one PC.</sub></p>

## Features

- **PC at a glance**: name, uptime, CPU and memory. Tap CPU or Memory for a **Processes** view: sort by memory or CPU and quit a program. Windows' own processes are listed but can't be quit.
- **Power**: shut down and restart, with a 60-second countdown you can cancel from the phone, and lock.
- **Quit apps**: one-tap tiles for programs you often close (Discord, Steam, …). Each tile shows whether the program is running.
- **Commands**: your own buttons, each running a PowerShell script from `scripts\`.
- **Apps**: the PC's localhost web apps with Start, Stop, Open and their log. An app can also be reached from the phone over HTTPS.
- **One config file**: every button and app lives in `web\config.json`. Save it and the change shows up within seconds, with no restart.
- **The Android app** handles several PCs, four colour themes and light/dark mode. To add a PC, scan the QR code on its page with the phone's camera.

## How it works

```
 Phone (Tailscale on)                         Windows PC
 ┌─────────────────┐   HTTPS over your     ┌──────────────────────────────────────────┐
 │ Android app     │   tailnet (WireGuard) │ tailscale serve  :443                    │
 │   or            │ ────────────────────► │      │  adds X-Forwarded-For: <phone IP> │
 │ browser page    │                       │      ▼                                   │
 └─────────────────┘                       │ pc-remote.exe   127.0.0.1:7070           │
                                           │   /api/state, /api/processes, …          │
                                           │   runs scripts\*.ps1, starts/stops apps  │
                                           └──────────────────────────────────────────┘
```

- **The server** is a small Rust program (`web\server`, about 2 MB of memory) that runs as a scheduled task when you log on, as your own user and without admin rights. It listens on `127.0.0.1` only.
- **Getting it onto the tailnet**: when it starts, the server runs `tailscale serve`, which publishes it at `https://<pc>.<tailnet>.ts.net/` with a real certificate. Tailscale handles encryption and device identity; the server never sees the internet.
- **Who may do what**: every request through `tailscale serve` carries the caller's tailnet IP. Devices listed in `allowControl` (and the PC itself) can press buttons; every other tailnet device gets a view-only page.
- **What a button does**: it runs a fixed script from `scripts\` with fixed arguments, taken from `config.json`. Nothing a request sends ever reaches a command line.
- **Two front ends**: the web page (`web\public\index.html`, plain HTML, no build step) and the Android app (`app\`, Jetpack Compose) both poll `GET /api/state` every few seconds. Both are drawn entirely from that state, so a new button or app only needs config.

## Requirements

- Windows 10 or 11 with Tailscale installed and logged in. In the [Tailscale admin console](https://login.tailscale.com/admin/dns), turn on **MagicDNS** and **HTTPS Certificates**; `tailscale serve` needs both.
- A phone on the same tailnet with Tailscale on. The app is Android 8 or newer; any phone browser works for the page.

## Install

### 1. On the PC

1. Download `pc-remote-v<version>-windows.zip` from [Releases](https://github.com/Radu0120/pc-remote/releases) and unzip it somewhere it can stay, for example `%LOCALAPPDATA%\PC Remote`.
2. Open PowerShell in that folder and run:

   ```powershell
   powershell -ExecutionPolicy Bypass -File install.ps1
   ```

   The installer:
   - checks that Tailscale is installed, connected, and has HTTPS certificates on;
   - creates `web\config.json` from the template and fills in the PC's tailnet name;
   - lists your tailnet devices and asks which may **control** the PC (all others can only look). Pick your phone;
   - registers and starts the "PC Remote" scheduled task, then opens the page at `http://127.0.0.1:7070`.

   To skip the question, use `install.ps1 -Allow "my-phone"` (tailnet device names, comma-separated). To change the list later, run `install.ps1 -Reconfigure`.

Windows SmartScreen may warn about `pc-remote.exe` the first time, because the exe isn't code-signed.

### 2. On the phone

- **Android app (recommended)**: install `pc-remote-v<version>.apk` from the same release (Android asks you to allow installs from your browser). On the PC's page, click the QR button, scan the code with the phone's camera and tap **Open in PC Remote**. The app asks before adding the PC. You can also type the PC's address, `<pc>.<tailnet>.ts.net`, under **Add your PC**.
- **Browser only**: open `https://<pc>.<tailnet>.ts.net/` and add it to your home screen.

### Updating

Run `web\install-task.ps1 -Remove` to stop the server, unzip the new release over the old folder, then run `install.ps1` again. Your `web\config.json` isn't in the zip, so it's kept. The app updates in place from a newer APK.

### Uninstalling

`web\install-task.ps1 -Remove` stops the server and removes the scheduled task. Then turn off its Tailscale routes (`tailscale serve status` lists them; `tailscale serve --https=443 off`) and delete the folder.

### From source

Clone the repository and run `install.ps1` the same way. It needs Rust (`cargo`), since `web\install-task.ps1` builds `web\server` and installs the result. Re-run `web\install-task.ps1` after changing the Rust code.

## Good to know

- **It takes over port 443 of the PC's tailnet name.** If you already serve something else there with `tailscale serve`, it's replaced. Other routes are left alone: the server records the ports it publishes (`web\serve-routes.json`) and only ever turns those off.
- **"Tailnet only" doesn't mean "only you".** Everyone on your tailnet can open the page and see the PC's name, uptime, load and app list. That includes family members who share your Tailscale login and devices shared in from other tailnets. Only `allowControl` devices can act. To hide the page from the others too, add a [Tailscale access rule](https://tailscale.com/kb/1018/acls) that lets only your devices reach this PC's port 443.
- **Never turn on Tailscale Funnel for this PC's port 443.** Funnel would put the page on the public internet. Visitors would be view-only, but anyone could see your PC's state.
- **Shutdown always waits 60 seconds.** The page and the app show a countdown with **Cancel**. There's no Sleep button on purpose: a sleeping PC can't be woken from the phone.
- **Apps you start from PC Remote keep running** when the server restarts or is removed, because they're started detached.
- **Config changes apply on the next poll**, except `port`, `tailnetHost` and `"remote": "serve"` routes, which need `web\install-task.ps1` to be re-run.
- **Logs**: `web\logs\server.log` for the server, `web\logs\<app id>.log` for each app's output.
- **The Android app needs Tailscale on.** If it says "Can't reach the PC", check that Tailscale is connected on the phone and that the PC is awake.

## Configuration

All buttons and apps live in `web/config.json` (copy of `web/config.example.json`, not tracked by git). The file is hot-reloaded: save it and the next poll shows the change. A broken edit is logged and the previous config stays in effect. `port`, `tailnetHost` and the `serve` routes are read at startup only; re-run `web\install-task.ps1` after changing them.

Top-level fields:

| Field | Meaning |
|---|---|
| `name` | Name shown for the PC on the page, in the app and in the QR link. Empty = the Windows computer name. |
| `port` | Port the server listens on, on 127.0.0.1. Default 7070. |
| `tailnetHost` | The PC's tailnet name, `<pc>.<tailnet>.ts.net`. Used for links and the QR code. Empty disables the QR. |
| `servePortOffset` | Added to an app's port to get its tailnet HTTPS port when `"remote": "serve"`. Default 10000. |
| `allowControl` | Tailscale IPs of the devices allowed to press buttons and start or stop apps. Every other tailnet device gets a read-only view. The PC itself is always allowed. |
| `apps` | The PC's local web apps (see below). |
| `actions` | Power, quit and command buttons (see below). |

### Actions

Each entry in `actions` runs one fixed script from `scripts/` with fixed arguments. Nothing from the request reaches the command line.

| Field | Meaning |
|---|---|
| `id`, `name` | Required. Unique id and the label shown on the button. |
| `kind` | Required. `"power"` and `"quit"` get their own sections; any other value (use `"command"`) lands in "Commands". |
| `script` | Required. File name in `scripts/`. |
| `args` | Fixed arguments passed to the script. |
| `icon` | One of `power`, `restart`, `lock`, `x`, `play`, `stop`, `terminal`, `discord`, `steam`. |
| `confirm` | `"hold"` (press and hold for 1.2 s), `"tap"` (confirm sheet), or absent to run on the first tap. |
| `process` | Image name (for example `Discord.exe`). Shows a running dot and greys the tile out when it is not running. |
| `hint` | A line of text shown in the confirm sheet. |
| `effect` | `"shutdown"`, `"restart"` or `"cancel"`. Lets the page track a pending shutdown and show the countdown banner. |
| `delaySeconds` | Passed to the script as `-DelaySeconds`; also the countdown length for `effect`. |

A command button:

```json
{
  "id": "steam-library",
  "name": "Steam library",
  "kind": "command",
  "script": "open-steam-library.ps1",
  "icon": "terminal",
  "confirm": "tap"
}
```

A quit-app tile, using `scripts/quit-app.ps1` with the process name:

```json
{
  "id": "quit-spotify",
  "name": "Spotify",
  "kind": "quit",
  "script": "quit-app.ps1",
  "args": ["-Name", "Spotify"],
  "process": "Spotify.exe",
  "icon": "x",
  "confirm": "tap"
}
```

### Apps

| Field | Meaning |
|---|---|
| `id`, `name`, `port` | Required. `port` is the whole health check: the app counts as running while something listens there. |
| `description`, `group` | Text under the name, and the heading it is listed under. |
| `start` | How to start it: `{cmd, args, cwd, env, hide}`. Without `start` the app is a link only, with no Start button. `hide: false` keeps a window visible (tray apps). |
| `stop` | Defaults to true when `start` is set. Use `false` for apps that should always stay up. |
| `stopCmd` | Graceful stop command (same shape as `start`). It runs first; if the port is still in use afterwards the process tree is killed. |
| `process` | Expected image name. Stop only kills listeners with this name, so a wrong port never kills a stranger. Set it. |
| `openPath` | Path appended when opening the app. Default `/`. |
| `scheme` | `"http"` (default) or `"https"` for apps that speak https themselves. |
| `startTimeoutSec` | How long to wait for the port after Start. Default 120. |
| `remote` | Access from the tailnet: absent (PC only), `"direct"` or `"serve"`. See Security before using either. |
| `remotePort`, `remotePath` | Send the phone link to another port or path than the PC link. |
| `keyFile`, `keyParam` | Path of a file holding a login key (`~` is the user profile). The key is appended to the open link as `?k=<key>` (or `keyParam`), and only for `allowControl` devices. |

An app:

```json
{
  "id": "notes",
  "name": "Notes",
  "description": "My notes server",
  "group": "Tools",
  "port": 3000,
  "process": "node.exe",
  "start": {
    "cmd": "node",
    "args": ["server.js"],
    "cwd": "C:\\Apps\\notes"
  },
  "remote": "serve"
}
```

Start the real program, not a wrapper that launches it and exits, so that Stop can find the process tree.

## Security

- **Reachable only over Tailscale.** The server binds to `127.0.0.1`; the only way in from another machine is `tailscale serve` on your own tailnet.
- **Who can act.** The server identifies the caller by the **last** `X-Forwarded-For` entry, which `tailscale serve` sets to the real tailnet IP; earlier entries can be forged and are ignored. Only `allowControl` IPs and the PC itself can run actions, start or stop apps, or see the process list.
- **No cross-site requests.** Every POST needs an `X-PC-Remote` header, which forces a CORS preflight that is never approved, so other websites can't make your browser press buttons. Requests with an unexpected `Host` header get `421` (DNS rebinding).
- **No input reaches a shell.** Scripts are fixed files with fixed arguments. Quitting a process goes by PID, only within the server's own Windows session, and never touches core Windows processes, the shell, or PC Remote and Tailscale themselves.
- **Least privilege.** The scheduled task runs as you, not elevated.
- **The app asks before adding a PC** it was handed through a `pcremote://` link, so a web page can't silently point it somewhere else.
- **Programs on the PC count as local.** A request to `127.0.0.1:7070` without `X-Forwarded-For` comes from the PC itself and has full access. Anything running as you could already do what PC Remote does, but keep it in mind if a local web app can be made to fetch arbitrary URLs: `/api/state` includes the login links built from `keyFile`.
- **Careful with an app's `remote` setting.** `"serve"` publishes the app over HTTPS on the tailnet, and every request then reaches the app **from 127.0.0.1**, which defeats apps that trust loopback traffic. Use it only for apps with their own login, or apps that treat requests carrying `X-Forwarded-For` as remote. `"direct"` links to `http://<pc>:<port>` and is only for apps that listen on all interfaces with their own auth. If unsure, leave `remote` out.
- **Releases.** The APK is signed with a release key held in GitHub secrets. The workflow runs only on tags pushed by the owner, never on pull requests.

Found a security problem? Please open a private [security advisory](https://github.com/Radu0120/pc-remote/security/advisories/new) instead of a public issue.

## Building from source

Server (needs Rust):

```powershell
cd web\server
cargo build --release
```

`install.ps1` and `web\install-task.ps1` do this and install the result. To try a build next to the running server: `web\server\target\release\pc-remote.exe --no-serve --port 7071`.

Android app (needs JDK 21 and an Android SDK with `platforms;android-37.1`):

```
cd app
./gradlew assembleRelease
```

The APK is `app/build/outputs/apk/release/pc-remote-release.apk`. Release signing reads these environment variables: `PCR_KEYSTORE` (path to a `.jks`), `PCR_KEYSTORE_PASSWORD`, `PCR_KEY_ALIAS`, `PCR_KEY_PASSWORD`. Local builds can set `pcremote.keystore`, `pcremote.keystorePassword` and `pcremote.keyAlias` in `app/local.properties` instead. Without either, the release build is signed with the local debug key. For personal builds you can preload a PC by adding `pcremote.defaultUrl=https://<pc>.<tailnet>.ts.net` to `app/local.properties`.

## Releasing

1. Bump the version in `web/server/Cargo.toml` and `versionName` (plus `versionCode`) in `app/build.gradle.kts`. The workflow refuses a tag that doesn't match both.
2. Push a tag such as `v1.0.0`. `.github/workflows/release.yml` builds the Windows zip and the APK and attaches both to a GitHub Release.

The APK is signed with the key in these repository secrets: `PCR_KEYSTORE_B64` (the `.jks` file, base64), `PCR_KEYSTORE_PASSWORD`, `PCR_KEY_ALIAS`, `PCR_KEY_PASSWORD`. Without them the release APK is signed with a throwaway debug key, and later releases can't update it. Make a key once and keep it safe; losing it means users must uninstall to update:

```
keytool -genkeypair -v -keystore pc-remote.jks -alias pc-remote -keyalg RSA -keysize 4096 -validity 36500
certutil -encode pc-remote.jks pc-remote.b64   # Windows; paste the content between the BEGIN/END lines as PCR_KEYSTORE_B64
```

## Project layout

- `web/`: the Rust server (`web/server/`), the web page (`web/public/`), the config and the scheduled-task installer. Developer notes: [`web/CLAUDE.md`](web/CLAUDE.md).
- `app/`: the Android app (Jetpack Compose, AndroidX only). Developer notes: [`app/CLAUDE.md`](app/CLAUDE.md).
- `scripts/`: the PowerShell scripts the buttons run (shut down/restart, lock, quit an app).
- `install.ps1`: the installer in the release zip.
- [`CLAUDE.md`](CLAUDE.md): repository overview for AI coding agents.

The web page and the app are two UIs for the same `/api`; a new kind of UI element has to be built in both.

## License

MIT, see [LICENSE](LICENSE).

The fonts Lora and Nunito Sans are bundled under the SIL Open Font License 1.1; the texts are in `web/public/fonts/` (`OFL-Lora.txt`, `OFL-NunitoSans.txt`). The Android app bundles the same fonts under the same licences.
