# PC Remote

Control your Windows PC from your phone, privately, over [Tailscale](https://tailscale.com/).

Shut it down, restart or lock it; quit programs that are hogging memory; run your own PowerShell scripts with one tap; start, stop and open the web apps your PC hosts on localhost. Use it from a native Android app or from a web page in any browser. On the PC, it's one small program that sits in the tray. Nothing is opened to the internet: only devices on your own tailnet can reach it, and only the ones you pick can press buttons.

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

<p align="center">
  <img src="docs/screenshots/pc-window.png" width="640" alt="The PC Remote window on the PC: a status checklist (running, Tailscale connected, HTTPS on, published on the tailnet, which devices can control the PC) and a QR code to connect a phone">
</p>
<p align="center"><sub>On the PC: the window behind the tray icon. Setup status, a QR code for the phone, devices, apps and settings.</sub></p>

## Features

- **PC at a glance**: name, uptime, CPU and memory. Tap CPU or Memory for a **Processes** view: sort by memory or CPU and quit a program. Windows' own processes are listed but can't be quit.
- **Power**: shut down and restart, with a 60-second countdown you can cancel from the phone, and lock.
- **Quit apps**: one-tap tiles for programs you often close (Discord, Steam, …). Each tile shows whether the program is running.
- **Commands**: your own buttons, each running a PowerShell script from `scripts\`.
- **Apps**: the PC's localhost web apps with Start, Stop, Open and their log. An app can also be reached from the phone over HTTPS.
- **One config file**: every button and app lives in `config.json`. Save it and the change shows up within seconds, with no restart.
- **A window on the PC** (from the tray icon) shows whether everything is set up (Tailscale, HTTPS, publishing), which tailnet devices may control the PC (a switch each), the apps, and settings such as starting with Windows. A QR code connects a phone.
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

- **The server** is one small Rust program, `pc-remote.exe` (about 3 MB of memory), installed per user in a folder you pick, without admin rights. It starts with Windows into the tray and listens on `127.0.0.1` only. Its window is a separate process that runs only while it's open.
- **Getting it onto the tailnet**: the server asks Tailscale for the PC's tailnet name and runs `tailscale serve`, which publishes it at `https://<pc>.<tailnet>.ts.net/` with a real certificate. Tailscale handles encryption and device identity; the server never sees the internet.
- **Who may do what**: every request through `tailscale serve` carries the caller's tailnet IP. Devices listed in `allowControl` (and the PC itself) can press buttons; every other tailnet device gets a view-only page.
- **What a button does**: it runs a fixed script from `scripts\` with fixed arguments, taken from `config.json`. Nothing a request sends ever reaches a command line.
- **Two remotes**: the web page (`web\public\index.html`, plain HTML, no build step, built into the exe) and the Android app (`app\`, Jetpack Compose) both poll `GET /api/state` every few seconds. Both are drawn entirely from that state, so a new button or app only needs config.

## Requirements

- Windows 10 or 11 with Tailscale installed and logged in. In the [Tailscale admin console](https://login.tailscale.com/admin/dns), turn on **MagicDNS** and **HTTPS Certificates**; `tailscale serve` needs both.
- A phone on the same tailnet with Tailscale on. The app is Android 8 or newer; any phone browser works for the page.

## Install

### 1. On the PC

1. Download `pc-remote-setup-<version>.exe` from [Releases](https://github.com/Radu0120/pc-remote/releases) and run it.
2. Pick a folder (the default is `%LOCALAPPDATA%\Programs\PC Remote`; no admin rights needed) and whether it starts with Windows. The installer adds a Start menu entry and an entry in Installed apps, then opens PC Remote.
3. The window's **Overview** lists what still needs doing, each with a button: install or log in to Tailscale, turn on HTTPS certificates. Then open **Devices** and switch on **Can control** for your phone. All other devices can only look.

The folder must be writable without admin rights (so not `Program Files`), since the config and logs live next to the exe. Updates go to the same folder.

Windows SmartScreen may warn the first time, because the installer isn't code-signed ("More info" → "Run anyway"). `SHA256SUMS.txt` in the release has the checksums.

### 2. On the phone

- **Android app (recommended)**: install `pc-remote-v<version>.apk` from the same release (Android asks you to allow installs from your browser). In the PC Remote window (or on the PC's page, with the QR button), scan the QR code with the phone's camera and tap **Open in PC Remote**. The app asks before adding the PC. You can also type the PC's address, `<pc>.<tailnet>.ts.net`, under **Add your PC**.
- **Browser only**: open `https://<pc>.<tailnet>.ts.net/` and add it to your home screen.

### Updating

PC Remote checks GitHub for a new release once a day and asks before installing it ("No" skips that version). Settings → **Check now** looks right away, and the daily check can be turned off there. An update downloads the new installer, checks it against the release's `SHA256SUMS.txt`, and runs it silently: PC Remote stops for a few seconds and starts again, with your settings kept. Running a newer installer by hand does the same. The Android app updates in place from a newer APK.

The checksum catches a broken download, not a compromised release: the installer and the checksums come from the same GitHub release.

### Uninstalling

Windows Settings → Apps → Installed apps → PC Remote → Uninstall (or PC Remote's Settings page → Uninstall). That stops it, turns off the Tailscale routes it published, and removes it from startup and the Start menu. Your `config.json` and your own scripts stay in the install folder; delete it if you don't need them.

### From source

Build it and the installer (see [Building from source](#building-from-source)) and run `web\installer\out\pc-remote-setup-<version>.exe`. The bare exe also runs on its own, with its data next to it, but without the Start menu entry, uninstaller or update checks.

## Good to know

- **It takes over port 443 of the PC's tailnet name.** If you already serve something else there with `tailscale serve`, it's replaced. Other routes are left alone: the server records the ports it publishes (`serve-routes.json`) and only ever turns those off.
- **"Tailnet only" doesn't mean "only you".** Everyone on your tailnet can open the page and see the PC's name, uptime, load and app list. That includes family members who share your Tailscale login and devices shared in from other tailnets. Only `allowControl` devices can act. To hide the page from the others too, add a [Tailscale access rule](https://tailscale.com/kb/1018/acls) that lets only your devices reach this PC's port 443.
- **Never turn on Tailscale Funnel for this PC's port 443.** Funnel would put the page on the public internet. Visitors would be view-only, but anyone could see your PC's state.
- **Shutdown always waits 60 seconds.** The page and the app show a countdown with **Cancel**. There's no Sleep button on purpose: a sleeping PC can't be woken from the phone.
- **Apps you start from PC Remote keep running** when the server restarts or is removed, because they're started detached.
- **Config changes apply within seconds** (Tailscale routes within 20 s), except `port`: quit PC Remote from the tray and start it again.
- **Closing the window keeps PC Remote running** in the tray. **Quit** in the tray menu stops it, and then the phone can't reach the PC until it starts again.
- **Files**: everything is in the install folder: `config.json`, `scripts\`, `logs\server.log` for the server and `logs\<app id>.log` for each app's output. The Settings page opens them.
- **The Android app needs Tailscale on.** If it says "Can't reach the PC", check that Tailscale is connected on the phone and that the PC is awake.

## Configuration

All buttons and apps live in `config.json` in the install folder (Settings → config.json → Edit). The first start writes it from [`web/config.example.json`](web/config.example.json). The file is hot-reloaded: save it and the next poll shows the change. A broken edit is logged and the previous config stays in effect. Only `port` needs a restart. The window's Devices switches and PC name edit the same file.

Top-level fields:

| Field | Meaning |
|---|---|
| `name` | Name shown for the PC on the page, in the app and in the QR link. Empty = the Windows computer name. |
| `port` | Port the server listens on, on 127.0.0.1. Default 7070. |
| `tailnetHost` | Leave empty: the PC's tailnet name (`<pc>.<tailnet>.ts.net`) is asked from Tailscale. Set it only to override that. |
| `servePortOffset` | Added to an app's port to get its tailnet HTTPS port when `"remote": "serve"`. Default 10000. |
| `allowControl` | Tailscale IPs of the devices allowed (the window's Devices switches edit this list) to press buttons and start or stop apps. Every other tailnet device gets a read-only view. The PC itself is always allowed. |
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
- **Least privilege.** PC Remote is installed per user and runs as you, never elevated.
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

The installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php):

```
"%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" /DAppVersion=1.0.0 web\installer\pc-remote.iss
```

It writes `web\installer\out\pc-remote-setup-1.0.0.exe`. To try a build next to an installed copy, run it as a test copy with its own folder: `pc-remote.exe --data <folder> --port 7071 --no-serve`. A test copy doesn't publish on the tailnet, start with Windows or check for updates.

Other switches: `--background` (start in the tray without the window; that's what Windows runs at sign-in), `--ui` (the window only), `--quit`, `--autostart on|off`, `--update` (check and install now), `--cleanup` (what the uninstaller runs).

Android app (needs JDK 21 and an Android SDK with `platforms;android-37.1`):

```
cd app
./gradlew assembleRelease
```

The APK is `app/build/outputs/apk/release/pc-remote-release.apk`. Release signing reads these environment variables: `PCR_KEYSTORE` (path to a `.jks`), `PCR_KEYSTORE_PASSWORD`, `PCR_KEY_ALIAS`, `PCR_KEY_PASSWORD`. Local builds can set `pcremote.keystore`, `pcremote.keystorePassword` and `pcremote.keyAlias` in `app/local.properties` instead. Without either, the release build is signed with the local debug key. For personal builds you can preload a PC by adding `pcremote.defaultUrl=https://<pc>.<tailnet>.ts.net` to `app/local.properties`.

## Releasing

1. Bump the version in `web/server/Cargo.toml` and `versionName` (plus `versionCode`) in `app/build.gradle.kts`. The workflow refuses a tag that doesn't match both.
2. Push a tag such as `v1.0.0`. `.github/workflows/release.yml` builds the installer `pc-remote-setup-<version>.exe` and the APK and attaches both, with `SHA256SUMS.txt`, to a GitHub Release. Installed copies find it through the GitHub API (`releases/latest`), which needs the repository to be public.

The APK is signed with the key in these repository secrets: `PCR_KEYSTORE_B64` (the `.jks` file, base64), `PCR_KEYSTORE_PASSWORD`, `PCR_KEY_ALIAS`, `PCR_KEY_PASSWORD`. Without them the release APK is signed with a throwaway debug key, and later releases can't update it. Make a key once and keep it safe; losing it means users must uninstall to update:

```
keytool -genkeypair -v -keystore pc-remote.jks -alias pc-remote -keyalg RSA -keysize 4096 -validity 36500
certutil -encode pc-remote.jks pc-remote.b64   # Windows; paste the content between the BEGIN/END lines as PCR_KEYSTORE_B64
```

## Project layout

- `web/`: the Rust program (`web/server/`: server, tray, window, installer), the web page (`web/public/`) and the config template. Developer notes: [`web/CLAUDE.md`](web/CLAUDE.md).
- `app/`: the Android app (Jetpack Compose, AndroidX only). Developer notes: [`app/CLAUDE.md`](app/CLAUDE.md).
- `scripts/`: the PowerShell scripts the buttons run (shut down/restart, lock, quit an app).
- [`CLAUDE.md`](CLAUDE.md): repository overview for AI coding agents.

The web page and the app are two remotes for the same `/api`; a new kind of UI element has to be built in both. The PC window (`web/server/src/ui.rs`) is not a remote: it's for setup and status.

## License

MIT, see [LICENSE](LICENSE).

The fonts Lora and Nunito Sans are bundled under the SIL Open Font License 1.1; the texts are in `web/public/fonts/` (`OFL-Lora.txt`, `OFL-NunitoSans.txt`). The Android app bundles the same fonts under the same licences.
