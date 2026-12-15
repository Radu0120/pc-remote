# PC Remote (web)

One page to control the PC from the phone: power (shut down, restart, lock), quit apps (Discord,
Steam), and find/start/stop/open the PC's localhost web apps.

- PC: http://127.0.0.1:7070 — Phone (tailnet): https://<pc>.<tailnet>.ts.net/ (add to home screen)
- Runs as the "PC Remote" scheduled task at logon (`install-task.ps1`; `-Remove` to undo).
  Log: `logs\server.log`; each app's output: `logs\<id>.log`.
- **Server: Rust, `server/`**. `install-task.ps1` runs `cargo build --release` (when cargo is present), then copies
  the exe to `web\pc-remote.exe` (gitignored) and runs that copy, so rebuilding never hits a locked exe. A
  compile error aborts before the running server is touched. `-Remove` unregisters the task. In a release zip the
  exe is already there and nothing is built.
  - Test next to the live one: `server\target\release\pc-remote.exe --no-serve --port 7071` (finds `web\` by
    walking up from the exe to the folder holding `config.json` + `public\`).
  - Why Rust: shelling out to `netstat` ×2 + `tasklist` per poll cost ~390 ms per `/api/state` and 75 MB. The
    server asks Windows directly (`GetExtendedTcpTable`, `CreateToolhelp32Snapshot`, `server/src/win.rs`):
    ~6 ms, 2 MB. No cache, so every poll is live.
- `name` in the config overrides the PC name shown everywhere (`pc_name`; default the Windows computer name).
- Config: `config.json` (gitignored; `config.example.json` is the template; apps + actions), hot-reloaded: `App::cfg()` re-reads it when its mtime changes, so a
  saved edit shows up on the next poll. A broken edit is logged and the old config kept. `port`, `tailnetHost`
  and the `remote: "serve"` routes still apply only at startup: re-run `install-task.ps1` for those.
- `public/index.html` is the whole UI (no build). It polls `GET /api/state`.

## Actions (power / quit / command buttons)

Each entry in `actions` runs a fixed `../scripts/<script>` with fixed `args` (no user input reaches the
command line). Fields are on the `ActionDef` type in `server/src/main.rs`.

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

Fields are documented on the `AppDef` type in `server/src/main.rs`. Things that matter:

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
  with `tailscale serve --bg --https=<port>`. It remembers the ports it published in `serve-routes.json` (in `web\`) and turns off only those that are no longer wanted. It never runs `tailscale serve reset`,
  so a user's own routes survive, except that an existing route on 443 is replaced (README says so).

## Known behaviour

- `Stop-ScheduledTask` ends conhost but not the server child; `install-task.ps1` kills it explicitly.
- The task still runs the server under `conhost --headless`: the server is a console program, and its helpers
  (taskkill, powershell, tailscale) are also started with `CREATE_NO_WINDOW`, so nothing flashes on screen.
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
SVG (`qrcode` crate, svg feature only); 404 when `tailnetHost` is empty. The page's QR button (hero, hidden on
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
