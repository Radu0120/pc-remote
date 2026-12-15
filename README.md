# PC Remote

Control a Windows PC from your phone over Tailscale. A small Rust server runs on the PC, listens on localhost only, and publishes itself on your tailnet with `tailscale serve`. You use it from a web page (any browser) or from a native Android app. You can shut down, restart or lock the PC, quit programs, run your own PowerShell scripts, and start, stop and open the PC's local web apps, all without opening a port to the internet.

<!-- screenshots: docs/screenshots/*.png -->

## Features

- CPU and memory stats for the PC. Tap them to open a Processes view: sort by memory or CPU, quit a program. System-critical processes are listed but cannot be quit.
- Power: shut down and restart (with a 60 second countdown you can cancel from the phone) and lock.
- "Quit apps" tiles for programs you want to close with one tap, for example Discord or Steam. Each tile shows whether the program is running.
- "Commands": buttons that run a PowerShell script from the `scripts/` folder.
- Apps: a list of the PC's localhost web apps, with Start, Stop, Open and a log view. An app can also be exposed on your tailnet.
- Everything above (buttons, apps) comes from one file, `web/config.json`. Saved edits are picked up within a few seconds.
- The Android app supports several PCs, four colour themes and light/dark. Add a PC by scanning the QR code shown on the PC's page, or by typing its tailnet name.

## Requirements

- A Windows 10 or 11 PC with [Tailscale](https://tailscale.com/) installed and logged in. HTTPS must be enabled for your tailnet (admin console, DNS page) because `tailscale serve` uses a real certificate.
- A phone on the same tailnet. Android for the app; anything with a browser for the web page.
- To build from source: Rust (cargo) for the server; JDK 21 and the Android SDK for the app.

## Install

### The PC

1. Download `pc-remote-v<version>-windows.zip` from the [Releases page](https://github.com/Radu0120/pc-remote/releases) and unzip it anywhere, for example `%LOCALAPPDATA%\PC Remote`. It contains `install.ps1`, `web\` (`pc-remote.exe`, `public\`, `config.example.json`, `install-task.ps1`) and `scripts\`.
2. In that folder, run:

   ```powershell
   powershell -ExecutionPolicy Bypass -File install.ps1
   ```

   The script checks that Tailscale is installed and logged in, creates `web\config.json` from `config.example.json` with the PC's tailnet name filled in, asks which of your tailnet devices may control the PC (this fills `allowControl`), registers the "PC Remote" scheduled task (it starts at logon, with no window) and opens the page.

   To install from source instead, clone the repository and run the same command. If `cargo` is present, `install.ps1` builds `web\server` automatically.

3. To uninstall, run `web\install-task.ps1 -Remove`.

On first start the server publishes itself with `tailscale serve` on port 443 of the PC's tailnet name, and publishes apps that have `"remote": "serve"` on their port plus 10000. It only removes or replaces routes it created itself. If you already serve something else on port 443 of this PC, **it will be replaced**.

The page is at `http://127.0.0.1:7070` on the PC and at `https://<pc>.<tailnet>.ts.net/` on the tailnet.

### The phone

Make sure Tailscale is on, then either:

- Install the APK from the same release (allow installing from your browser when Android asks), open the app and choose "Add your PC". Scan the QR code from the PC page's QR button with the phone's camera and tap "Open in PC Remote", or type the PC's tailnet name.
- Or just open `https://<pc>.<tailnet>.ts.net/` in the phone's browser and add it to the home screen.

The app asks before it adds a PC it was handed through a `pcremote://` link.

## Configuration

All buttons and apps live in `web/config.json` (copy of `web/config.example.json`, not tracked by git). The file is hot-reloaded: save it and the next poll shows the change. A broken edit is logged and the previous config stays in effect. `port`, `tailnetHost` and the `serve` routes are read at startup only; re-run `web\install-task.ps1` after changing them.

Top-level fields:

| Field | Meaning |
|---|---|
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

- The server binds to 127.0.0.1 only. The only way in from another machine is `tailscale serve` on your own tailnet; nothing is opened to the internet.
- "Tailnet only" does not mean "only you". Other people's devices on the same tailnet (for example a family member who shares your Tailscale login) can reach the page. Every tailnet device can view the page and the stats. Only devices whose Tailscale IPs are in `allowControl` (plus the PC itself) can press buttons, start or stop apps, or see the process list. The server identifies the caller by the last `X-Forwarded-For` entry, which `tailscale serve` sets to the real tailnet IP.
- Every POST needs an `X-PC-Remote` header, which forces a CORS preflight that is never approved, so other websites cannot make your browser post to the server. Requests with an unexpected `Host` header get 421 (DNS rebinding).
- Scripts are fixed files with fixed arguments. Nothing from a request reaches a command line.
- Quitting a process is by PID, within the server's own Windows session. It never touches core Windows processes, the shell, or PC Remote and Tailscale themselves.
- Shutdown and restart always run with a 60 second delay so there is time to cancel.
- Be careful with an app's `remote` setting. `"serve"` publishes the app over HTTPS on the tailnet, and every request then reaches the app from 127.0.0.1, which defeats apps that trust loopback traffic as "local". Use it only for apps that have their own login, or that can tell serve traffic apart (it adds `X-Forwarded-For`). `"direct"` links to `http://<pc>:<port>` and is only for apps that listen on 0.0.0.0 with their own auth. Leave `remote` out if unsure.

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
