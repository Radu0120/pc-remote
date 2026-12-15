# PC Remote (web)

One page to control the PC from the phone: power (shut down, restart, lock), quit apps (Discord,
Steam), and find/start/stop/open the PC's localhost web apps.

- PC: http://127.0.0.1:7070 — Phone (tailnet): https://<pc>.<tailnet>.ts.net/ (add to home screen)
- **Server: Rust, `server/`**, one exe (`pc-remote.exe`) that is also the tray icon and the PC window;
  `installer/` builds its setup. Why Rust: shelling out to `netstat` ×2 + `tasklist` per poll cost ~390 ms per `/api/state` and 75 MB.
  The server asks Windows directly (`GetExtendedTcpTable`, `CreateToolhelp32Snapshot`, `server/src/win.rs`):
  ~6 ms, 3 MB private. No cache, so every poll is live.
- `name` in the config overrides the PC name shown everywhere (`pc_name`; default the Windows computer name).
- Config: `config.json` in the data folder (`config.example.json` here is the template, written on first start;
  apps + actions), hot-reloaded: `App::cfg()` re-reads it when its mtime changes, so a saved edit shows up on the
  next poll. A broken edit is logged and the old config kept. Only `port` needs a restart; `tailnetHost` and the
  `remote: "serve"` routes are re-checked every 20 s (`watch_tailscale`).
- `public/index.html` is the whole page (no build). It polls `GET /api/state`. The files in `public/` are embedded
  (`server/src/assets.rs`); a debug build reads them from disk, so page edits need no rebuild. Extra files in the
  data folder's `public\` (e.g. `pc-remote.apk`) are served first.

## The exe: roles, install, update, data (`server/src/main.rs`)

- Installing is the Inno Setup installer's job (`installer/pc-remote.iss`, AppId `{22d827cc-…}`): per user
  (`PrivilegesRequired=lowest`), the user picks the folder (default `{autopf}` = `%LOCALAPPDATA%\Programs\PC
  Remote`; this PC: `D:\Apps\PC Remote`), Start menu entry, Installed apps entry, `unins000.exe`. Why not MSI:
  a self-updating exe fights MSI's file tracking (Repair restores the old exe, the listed version goes stale),
  and a per-user MSI with a folder page is awkward in WiX. An MSI only makes sense for GPO/Intune.
  - Before copying, `PrepareToInstall` runs `{app}\pc-remote.exe --quit` (`CloseApplications=no`). Careful:
    that runs the OLD exe. A pre-installer build (the self-installing one, never released) doesn't know
    `--quit` and self-installs to AppData instead; that happened once while migrating this PC.
  - The "Start with Windows" task (first install only) runs `--autostart on`. A silent install is an update and
    starts the app again (`/NOSTART=1` skips that, for testing). Uninstall runs `--cleanup` first.
  - Testing the installer next to the live copy: `/VERYSILENT /NOSTART=1 /DIR=<scratch>`. It shares the AppId,
    so it takes over the Installed apps entry and Start menu shortcut; an empty `/TASKS=` does NOT deselect the
    autostart task (it repointed the Run value once). Reinstall the real one afterwards.
  - Build: `ISCC.exe /DAppVersion=x.y.z installer\pc-remote.iss` → `installer\out\` (gitignored). Here:
    `D:\Apps\Inno Setup 6\ISCC.exe`; CI uses the runner's copy or choco.
- Data folder = the exe's folder (`install::exe_dir`), or `--data`. A bare exe anywhere runs as a portable
  copy (no uninstaller → no update checks, no Uninstall button).
- Updates (`update.rs`): GitHub `releases/latest` via System32 `curl.exe` (no TLS crate), env `PCR_UPDATE_API`
  overrides the URL for tests. Asset `pc-remote-setup-*.exe` + `SHA256SUMS.txt` (`sha2` crate); then runs the
  setup `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /DIR=<exe dir>`. The tray process checks 60 s after
  start, then daily, only for installed copies; it asks once per version (No → HKCU `Software\PC Remote`
  "SkipVersion"), "CheckUpdates"="0" turns it off (Settings toggle). `--update` = Settings → Check now (checks
  and installs without asking again; message boxes report the outcome). While the repo is private the API
  answers 404 and nothing happens. The checksum guards against corruption, not a compromised release.
  - Tested end to end with a fake release: `python -m http.server` serving a `latest.json` +
    setup + sums from `E:\Scratch\pc-remote\update\srv`, then `PCR_UPDATE_API=… pc-remote.exe --update`.
- Start with Windows: HKCU Run value "PC Remote" = `"<exe>" --background`, owned by the app (`--autostart`,
  Settings toggle). `--cleanup` removes it only if it points at this exe.
- The installed copy: server + tray, and opens the window. `--background` = same without the window (the HKCU
  Run value "PC Remote" = start with Windows). Already running → it just opens the window.
- `--ui` = the window only, a separate process (egui/glow, `ui.rs`), so the resident part stays ~3 MB private;
  the window costs ~260 MB (mostly the GL driver) while open. Closing it leaves the tray. Tray Quit asks first
  (the phone loses the PC).
- `--cleanup` (the uninstaller): stops it, unpublishes its serve routes, removes its Run value, HKCU
  `Software\PC Remote` and unchanged built-in scripts. The uninstaller then deletes logs\, serve-routes.json and
  the exe. config.json and the user's scripts stay.
- Data folder = install folder: config.json, scripts\ (the built-in five are rewritten from the exe at each
  start when they differ, so edits to those are lost: users make their own scripts), logs\, serve-routes.json.
- Single instance per data folder: named mutexes `Local\PCRemote-<fnv(data dir)>-server/-window`, and a quit
  event `-quit` (`sys.rs`).
- Test copy next to the live one (no Run value, no update checks): `pc-remote.exe --data <folder> --port 7071
  --no-serve`. Use `E:\Scratch\pc-remote\desktop\data`.
- Tailnet name: from `tailscale status --json` (`tailscale.rs`), every 20 s; `tailnetHost` in config overrides.
- `/api/local/status` (direct loopback only, for the window): version, port, tailnetHost, serve {ok, message},
  clients [{ip, agoMs, canControl}] (every non-local `/api/` caller is recorded).
- `build.rs` writes the icon/version/manifest `.res` by hand (no rc.exe/Windows SDK here) and links it.
- The window is not a third remote: no power/quit buttons. It's setup and status (Overview checklist with fix
  buttons, QR; Devices with a Can-control switch per tailnet peer → `allowControl`; Apps start/stop/open;
  Settings: start with Windows, PC name, files, updates, uninstall). It writes config.json itself (`edit_config`, key
  order kept, short scalar arrays inline). Same Bookshelf rose palette and fonts as the app and page.
- Mouse-wheel scrolling is eased by the window itself (`Wheel` in `ui.rs`, via `raw_input_hook`): egui moves a
  notch into place in ~0.1 s, which felt jagged. Notches become a Start/Move…/End touch sequence of point
  deltas (touch mode, so egui doesn't smooth them again); End goes out a frame after the last step, since
  End clears egui's pending delta. Touchpad deltas (< 8 points) pass through untouched.

## Actions (power / quit / command buttons)

Each entry in `actions` runs a fixed `scripts\<script>` from the data folder with fixed `args` (no user input reaches the
command line). Fields are on the `ActionDef` type in `server/src/server.rs`.

- To add "quit X": `"script": "quit-app.ps1", "args": ["-Name", "X"], "process": "X.exe", "kind": "quit"`.
  `process` drives the running dot and greys the tile out when X isn't running.
- `kind`: `"power"` and `"quit"` get their own sections; any other kind (use `"command"`) lands in "Commands"
  on the page and in the app. The app's help sheet ("?" in the header) explains this schema to users: keep it
  in step (`HelpSheet` in `app/.../ui/Screen.kt`). Icons: the names in `Icons.names` (app) / `i-*` symbols (page).
- `confirm`: `"hold"` (1.2 s press-and-hold, for shutdown/restart), `"tap"` (sheet with a button), absent = immediate.
- Shutdown safety: shutdown/restart always pass `-DelaySeconds 60`, so there is a minute to cancel. The
  server remembers the pending shutdown (Windows can't be asked without cancelling it) and the page shows a
  countdown banner with Cancel (`cancel-shutdown` action = `shutdown /a`).
- **No Sleep button** until Wake-on-LAN works: a sleeping PC can't be woken from the phone.
- **Never trigger shutdown/restart/lock to test.** Test quit scripts with `-DryRun`.

## Adding an app

Fields are documented on the `AppDef` type in `server/src/server.rs`. Things that matter:

- `port` is the whole health check: "running" = something listens there.
- `process` (image name) limits Stop to listeners with that name. Set it, so a wrong port never kills a stranger.
- Start the real program, not a wrapper that does `start "" x.exe` and exits: then Stop can find the tree
  (launch `app.exe` directly, not `app.bat`).
- Tray apps with a window: `"hide": false`, or `windowsHide` hides their window too.
- Graceful stop: `stopCmd` runs first (e.g. the app's own `-quit` flag), then `taskkill /T`, then `/T /F`.
- Leave out apps that share a port with another (only one can run at once) and dev tools.

## Phone access and security (read before changing `remote` or `allowControl`)

Other people's devices on the same tailnet (e.g. family sharing one Tailscale login) can reach the page too, so
"tailnet only" does not mean "only me".

- The server listens on 127.0.0.1 only; `tailscale serve` publishes it on 443. It tells devices apart
  by the **last** `X-Forwarded-For` entry (serve appends the real tailnet IP; earlier entries are forgeable).
  Only IPs in `allowControl` (the owner's phone, this PC's own tailnet IP) and direct local requests may run actions
  or start/stop apps. Others get a view-only page (no power/quit sections).
- POSTs need the `X-PC-Remote: 1` header (forces a CORS preflight that is never approved: no CSRF from
  other sites). Requests with a Host other than our own names get 421 (DNS rebinding).
- Per-app `remote`:
  - absent = PC only.
  - `"direct"` = `http(s)://<pc>.<tailnet>.ts.net:<port>`, only for apps listening on 0.0.0.0 **with their own auth**.
    Plain http, so the phone browser shows its HTTPS-First warning. `remotePort` + `remotePath` let the phone
    link go to a different listener than the PC link (e.g. a login-protected UI on another port, while the
    admin dashboard on the main port answers only loopback anyway).
  - `"serve"` = HTTPS via tailscale serve on (remotePort ?? port) + 10000, with Tailscale's real Let's
    Encrypt cert (no warning, auto-renewed). **Every tailnet request then reaches the app from 127.0.0.1**,
    which defeats apps that trust loopback. Allowed only where the app tells serve traffic apart:
    - An app with its own per-user login, where the client IP is at most a login rate-limit key. If it speaks
      https itself with a self-signed cert (`scheme: "https"`), serve proxies it as `https+insecure` and the PC
      also opens the serve URL (`https://<pc>.<tailnet>.ts.net:<port+offset>`) instead of 127.0.0.1.
    - An app that grants a keyless owner/agent role only to loopback requests WITHOUT `X-Forwarded-For` (serve
      always adds it), so tailnet requests need a key. Watch its key cookie: `SameSite=Strict` is dropped on
      the redirect after opening the link from another app, so use `Lax`, plus `Secure` behind serve.
    - NOT an app whose admin surface is gated on loopback IP alone (e.g. a config editor or installer sharing a
      listener with the public UI): on serve every tailnet device would get admin. It would need the same
      `X-Forwarded-For` check first. Not apps with no auth either.
  - A self-signed cert does NOT avoid browser warnings; serve's real certificate does, hence `https+insecure`.
- `keyFile` (a login key file, `~` = user profile): the open link gets `?k=<key>` (or `keyParam`) so it signs
  in as owner (the app may then move it to a cookie). Added only for `allowControl` devices, because other
  tailnet devices can read `/api/state` too.
- Serve config: the server publishes 443 (itself) and each `remote: "serve"` app on port + `servePortOffset`
  with `tailscale serve --bg --https=<port>`. It remembers the ports it published in `serve-routes.json` (in the data folder) and turns off only those that are no longer wanted. It never runs `tailscale serve reset`,
  so a user's own routes survive, except that an existing route on 443 is replaced (README says so).

## Known behaviour

- The release exe is a GUI-subsystem program (no console); its helpers (taskkill, powershell, tailscale) are
  started with `CREATE_NO_WINDOW`, so nothing flashes on screen.
- `"hide"` uses `show_window(SW_HIDE)` (stable in Rust 1.100), which hides GUI windows too. Apps start with `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`; a thread per launch waits for
  the exit code (for the starting/failed state).
- Apps are spawned detached, so restarting the server leaves them running.
- Apps started some other way (Startup folder, tray) still show as running and can be stopped by port.
  For an app whose tray helper is a separate process, that kills the server but leaves the tray when the app
  wasn't launched from here.

## Processes

`GET /api/processes` (control devices only, view-only → 403) lists processes grouped by (image, session):
`{name, count, mem, cpu, canQuit, why}` + `memUsed`/`memTotal`. `mem` is the private working set (Task
Manager's "Memory"), null when the process can't be opened. `cpu` is the delta since the previous call
(a cold call samples twice, 500 ms apart). The listed total is well under `memUsed` (kernel pools, cache,
compression, shared memory, unreadable processes): the app says so instead of pretending it adds up.

`POST /api/processes/quit?name=X` (X-PC-Remote header + control) runs `quit-app.ps1 -Id <pids> -GraceSeconds 8`.
Safety, in `protected_reason`: only processes in the server's own session; never a `PROTECTED` image (Windows
core, the shell) nor PC Remote's own chain (pc-remote, conhost, powershell, tailscale); quits by PID, so a
same-named process in another user's session (there is a session 2 on this PC) is never touched. Name chars
are restricted. Both UIs have the view: the app's `ProcessesView` and the page's `#procs` overlay (opened from
the CPU/Memory stats on control devices; `#processes` history entry so phone Back closes it). Keep them in step.

## Connect a phone (QR) and the app banner

`GET /api/connect` (any allowed device) → `{url: "https://<tailnetHost>/", name: <hostname>, svg}`, the QR as
SVG (`qrcode` crate, svg feature only); 404 while the tailnet name is unknown. The page's QR button (hero, hidden on
Android) shows it. A phone camera opens the page; on Android a dismissable banner ("Open in PC Remote",
localStorage `pcr-hide-app-banner`, not on localhost) fires
`intent://add?url=…&name=…#Intent;scheme=pcremote;package=com.radu0120.pcremote;end`, and the app asks before
adding the PC. No in-app scanner: that would need a camera/ML library (AndroidX-only rule). The other PC still
needs its own PC Remote and this phone in its `allowControl`.

## Look

The page uses the app's Bookshelf look (2026-12-15): the same rose palette as `app/.../ui/Theme.kt` (light and
dark via `prefers-color-scheme`), Lora + Nunito Sans from `public/fonts/` (copies of `app/src/main/res/font`;
the server maps `.ttf` to `font/ttf`), flat cards, book-cover avatars with the app's hue hash, the app's icon in
`icon.svg`. The page has the app's Processes view and "?" help sheet (keep the help text in step with the app's
`HelpSheet`); it has no settings or theme picker (one PC, rose only). Colour/type changes go in both.
