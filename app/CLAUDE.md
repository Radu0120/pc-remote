# PC Remote Android app

A native Jetpack Compose client of the PC's `/api` (served by `web/server`). Replaced the Capacitor shell on
2026-12-15: cold start 1.3–1.8 s → ~0.5 s, memory ~108 MB + ~115 MB WebView renderer → ~40 MB PSS (measured on a mid-range Samsung).

- Build: JDK 21, then `./gradlew assembleRelease` (SDK path in `local.properties`).
  Output: `build/outputs/apk/release/pc-remote-release.apk`. Release is R8-shrunk. Signing reads `PCR_KEYSTORE`,
  `PCR_KEYSTORE_PASSWORD`, `PCR_KEY_ALIAS`, `PCR_KEY_PASSWORD`; without them it uses the local debug key (so
  personal builds install over older ones). `pcremote.defaultUrl=https://<pc>.<tailnet>.ts.net` in `local.properties`
  preloads a PC. A debug Compose build is much slower: don't judge speed from it.
- Install over USB: `adb install -r build/outputs/apk/release/pc-remote-release.apk`
  Without USB: copy the APK to `<install folder>\public\pc-remote.apk` (this PC: `D:\Apps\PC Remote`) and open
  https://<pc>.<tailnet>.ts.net/pc-remote.apk on the phone.
- Toolchain: AGP 9.2.1 (compiles Kotlin itself, no kotlin.android plugin), Gradle 9.4.1, Kotlin compose plugin
  2.4.0, compose-bom 2026.12.00. Compose 1.13 needs compileSdk 37.1 (`platforms;android-37.1`) and AGP ≥ 9.1.
- No libraries beyond AndroidX: JSON is `org.json`, HTTP is `HttpURLConnection`.

## Layout

- `Api.kt`: `DEFAULT_URL` (preloaded PC, from `pcremote.defaultUrl`; empty in release builds), `Api.baseUrl` (@Volatile, the selected PC), data classes mirroring `/api/state`, GET/POST. POSTs send
  `X-PC-Remote: 1` like the page. The server's device allowlist applies as for the page: Tailscale must be on.
- `MainViewModel.kt`: polls `/api/state` while the activity is STARTED (1.5 s while something is starting or
  busy, else 4 s; an action kicks an immediate refresh). Holds busy sets, open rows, logs, toasts.
- `Prefs.kt`: settings in SharedPreferences `pc-remote` (theme, mode, pcs JSON, current). The PC list may be empty
  (fresh install without `pcremote.defaultUrl`, or every PC removed): `current` is "", nothing polls, and the
  body shows `Welcome` ("Add your PC", the same `AddPcForm` as Settings). `normalizeUrl`
  accepts http/https with a plain host (letters, digits, `.`, `-`) and keeps scheme://host:port only.
- `MainActivity.kt`: handles `pcremote://add?url=…&name=…` (the PC page's "Open in PC Remote" banner, see
  `web/CLAUDE.md` "Connect a phone") by *offering* the PC: a confirm sheet, never a silent add. singleTask, so
  it also arrives via onNewIntent. Status-bar icons follow the chosen light/dark mode.
- `ui/Theme.kt`: **Bookshelf's look** (2026-12-15, taken from Bookshelf, the author's reading app): its
  light/dark palette (warm paper / neutral dark, rose accent), Lora for headings, Nunito Sans for text
  (`res/font/*.ttf`, variable wght, converted from @fontsource woff2, SIL OFL; licence texts in `web/public/fonts/`). Plus the page's stroke
  icons as ImageVectors (`Icons.named` maps the config's icon names). No gradients; cards are flat with a 1 px
  edge and a soft shadow. App avatars are little Bookshelf covers (`hsl(hash, 22%, 36%)`).
- `ui/Screen.kt`: the whole UI: app bar (status, "?" help), host card whose CPU/Memory stats open the
  Processes view, shutdown banner with countdown/Cancel, power/quit/command tiles, grouped app rows
  (Start/Open, expand for facts, Stop, Log), confirm sheet (tap, or 1.2 s hold for `confirm: "hold"`), toasts.
  - Processes view: polls `/api/processes` every 2.5 s while open (`MainViewModel.openProcesses`), sorts by
    memory or CPU, explains the gap between the listed total and "used", quits by name via a confirm sheet;
    protected rows are dimmed with the server's reason. See `web/CLAUDE.md` "Processes" for the safety rules.
  - Help sheet: how to add buttons/apps via `config.json` (in the PC Remote install folder). Keep it in step with the config schema.
    Title row with the X stays fixed above the scrolling body. Says "agent", not a specific product.
  - Settings sheet (sliders icon): PC list (switch, remove, add by address or via the PC page's QR), four
    themes (`Themes` in Theme.kt: rose = Bookshelf, sage, slate, plum; each a light+dark Palette) and
    System/Light/Dark. Switching PC resets per-PC state; `refresh()` drops replies from the previous PC.
    The host card's name row opens settings when there is more than one PC. Themes are app-only (the page
    keeps Bookshelf rose).
- Icon: Bookshelf favicon style, cream monitor + rose power sign on a rose (#8a4a52) square
  (`drawable/ic_pc_foreground.xml`, `ic_pc_background.xml`); `ic_pc_monochrome.xml` for themed icons.

## Two UIs — the cost of going native

The web page (`web/public/index.html`) stays (other people's devices on the same tailnet, the PC itself, any browser), so **a UI feature now
has to be built twice**. To keep that rare, the app is data-driven: apps, actions, groups, icons, confirm style,
tones and hints all come from `/api/state` (i.e. the PC's `config.json`). Adding an app or a script button needs only
config. Only a new *kind* of UI element needs a change in both `index.html` and `ui/Screen.kt`.

## Ideas

Quick Settings tile (lock / shut down), a notification with Cancel during a shutdown countdown, a Glance
widget, Wake-on-LAN once the PC supports it.
