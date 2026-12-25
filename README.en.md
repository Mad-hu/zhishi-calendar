# Zhishi Calendar (知时日历)

A lightweight Windows desktop calendar utility: it takes over the taskbar clock — click the clock at the bottom-right corner to open a panel with a monthly calendar, Chinese lunar dates, solar terms, statutory holidays, Chinese almanac (黄历) and live weather.

**Windows 10 / 11 x64 · Rust · No ads · No account · No telemetry · MIT**

<p align="center">
  <img src="docs/screenshots/main.png" width="360" alt="Zhishi Calendar main panel">
</p>

## Features

- **Taskbar clock takeover**: left-click the taskbar clock (or tray icon) to toggle the panel; right-click for the menu (Show / Settings… / Exit). On Windows 10 it also replaces the clock text with two lines (time + weekday/date) adapted to the taskbar theme; on Windows 11 the native clock look is kept and only the click behavior is taken over. The clock is restored on exit.
- **Monthly calendar**: Gregorian / lunar dates, 24 solar terms, statutory holiday 「休 / 班」 (rest / work) badges (including adjacent-month cells), quick year / month picker.
- **Almanac (黄历)**: suitable / avoid activities, day officer, clash, Nayin, fetal spirit, constellation, Pengzu taboos, etc.
- **Weather**: current conditions plus hourly / 7-day forecast; automatic IP-based location or city search; hover the weather area to expand a detail card. Powered by Open-Meteo with wttr.in as fallback, no API key. The last successful result is cached locally so offline use shows the cached data marked as stale.
- **Dark mode**: Appearance option 「自动 / 浅色 / 深色」 (Auto / Light / Dark); Auto follows the Windows light/dark setting in real time.
- **Layout**: choose Auto / Portrait / Landscape in Settings (applied immediately). In Auto mode, a small available screen height (e.g. 1366×768 at 125% scaling) switches to a two-column layout — time & almanac on the left, full calendar on the right. In Landscape mode the Settings page keeps the wide width and lays out its content in two columns; the window height fits its content and remains scrollable when needed.
- **Auto update**: checks for a newer release in the background after launch, downloads and verifies it (SHA-256); when ready, **Settings → About → Software Update** shows an "Update now" button that hands over to a small updater helper which replaces files after the app exits and restarts it — never silently replacing the running binary.
- **Settings & autostart**: start with Windows (on by default, can be disabled); single instance, stays in the tray, starts silently.

## Download & Install

Get the latest version from [Releases](https://github.com/Mad-hu/zhishi-calendar/releases):

**Option 1 — Installer (recommended)**

1. Run `ZhishiCalendar-<version>-Setup-x64.exe`;
2. Follow the wizard (default directory `%LOCALAPPDATA%\Programs\ZhishiCalendar`, no admin rights required); Start-menu / desktop shortcuts and an uninstall entry are created;
3. The app starts silently in the tray; click the taskbar clock or tray icon to open the panel;
4. New versions are checked and downloaded in the background; click **Update now** in **Settings → About → Software Update**. The running instance exits gracefully before files are replaced.

**Option 2 — Portable zip**

1. Download and extract `ZhishiCalendar-<version>-windows-x64.zip`;
2. Keep `zhishi-calendar.exe` and `zhishi_clock.dll` in the same folder and run the exe;
3. The portable build also supports auto update (it replaces files in its own folder, so the folder must be writable).

Notes:

- "Start with Windows" is enabled on first run and can be turned off in **Settings → General**;
- Exit via right-click on the taskbar clock / tray icon → **Exit** (restores the taskbar clock and uninstalls the hook);
- Tested on Windows 10 and Windows 11 23H2 only; issues on other builds are welcome;
- The binaries are not code-signed, so SmartScreen may warn on first run — choose "More info → Run anyway";
- SHA-256 checksums for every release asset are attached as `SHA256SUMS.txt`.

## Usage

| Action | Description |
| --- | --- |
| Left-click taskbar clock / tray icon | Open or hide the panel |
| Right-click taskbar clock / tray icon | Show / Settings… / Exit |
| Click outside the panel | Hide the panel |
| Hover the weather area | Expand weather card; click "View details" for the weather dialog |
| `←` / `→` | Previous / next month |
| `↑` / `↓` | Select date by week |
| `T` | Jump to today |
| `Esc` | Close dialog / settings / picker |
| Settings → General → Appearance | Auto (follow system) / Light / Dark |
| Settings → General → Layout | Auto / Portrait / Landscape (applied and saved immediately) |
| "?" next to Weather location | Hover to read the weather source & geolocation note |
| Settings → About → Software Update | Update status; "Update now" when a new version is ready |

## Data Sources & Privacy

| Data | Source | Notes |
| --- | --- | --- |
| Weather | [Open-Meteo](https://open-meteo.com/) (primary), [wttr.in](https://wttr.in/) (fallback) | Only city coordinates are sent; no account or API key; results cached locally |
| City search | Open-Meteo Geocoding API | Only the typed keyword is sent |
| Auto location | [ipwho.is](https://ipwho.is/) (fallback [myip.ipip.net](https://myip.ipip.net/)) | Estimates the city from IP geolocation; no OS location permission, nothing stored |
| Lunar dates / solar terms / almanac | [tyme4rs](https://crates.io/crates/tyme4rs) 1.5 | Computed locally; cross-checked against lunar-javascript 1.7.9 for every day of 2025–2027 |
| Statutory holidays | General Office of the State Council notices (2026 / 2027) | Built-in fallback; fetched once from `data/holidays.json` in this repo when the local cache is missing or does not cover next year, then stored locally and not re-fetched |
| Software update | GitHub Releases (`Mad-hu/zhishi-calendar`) | One check after launch; downloaded package is verified with SHA-256 |

- Config lives in `%APPDATA%\ZhishiCalendar\config.json` (weather mode, city, autostart, appearance, layout).
- Cache and downloads live in `%LOCALAPPDATA%\ZhishiCalendar\`: `wx\` (weather cache), `holidays.json` (holiday cache), `update\` (update package & helper).
- No ads, no analytics SDK, no tracking, no account system; no network requests other than weather / city search / holidays / update check.
- "Start with Windows" uses the per-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` key and can be disabled in Settings.

## Build from Source

Requirements: Rust 1.100+ (MSVC toolchain, edition 2024) and Visual Studio Build Tools (C++ workload). Static CRT is enabled via `.cargo/config.toml`; the binaries do not need the VC++ redistributable.

```powershell
# 1. Build the taskbar clock module (produces zhishi_clock.dll)
cd zhishi-clock
cargo build --release

# 2. Build the main app (produces zhishi-calendar.exe)
cd ..\zhishi-calendar
cargo build --release

# 3. Put both outputs in the same folder and run
```

Outputs: `zhishi-clock\target\release\zhishi_clock.dll` and `zhishi-calendar\target\release\zhishi-calendar.exe`.

### Test & Package

```powershell
# Unit tests
cd zhishi-calendar
cargo test --locked

# Off-screen render smoke test (8 UI states, no clock hook, no network)
python tools\smoke.py

# Package: zip + SHA256SUMS.txt + update.json + Inno Setup installer
python tools\package.py
```

Artifacts are written to `dist\`: `ZhishiCalendar-<version>-windows-x64.zip`, `ZhishiCalendar-<version>-Setup-x64.exe`, `SHA256SUMS.txt`, `update.json`.
Set `INNO_SETUP_HOME` or install Inno Setup to `Program Files\Inno Setup 7`; pass `--no-installer` to build only the zip.

### Project Layout

```
zhishi-calendar/   Main app: custom-drawn UI (windows-rs), calendar data, weather, updater, tray
zhishi-clock/      Taskbar clock injection DLL (SetWindowsHookEx + clock window subclassing)
installer/         Inno Setup script and installer usage notes
data/              Data served from the repo (holidays.json: statutory holidays)
tools/             Packaging (package.py), smoke test (smoke.py), icon & sponsor scripts
docs/              README screenshots and sponsor QR codes
.github/workflows/ CI (fmt / clippy / test / smoke) and release workflow
```

### Debug Environment Variables

| Variable | Purpose |
| --- | --- |
| `ZHISHI_SHOW=1` | Show the panel right after launch (default: silent) |
| `ZHISHI_MOCK=1` | Use fixed weather data for offline debugging |
| `ZHISHI_DATA=<dir>` | Use a custom config / cache directory (skips autostart registry writes) |
| `ZHISHI_NOW="2026-12-25 09:30:00"` | Freeze the current time (for off-screen capture) |
| `ZHISHI_STATE=ok\|hover\|wxw\|settings\|about\|...` | UI state for `ZHISHI_CAPTURE` |
| `ZHISHI_THEME=light\|dark` | Theme used for capture |
| `ZHISHI_LAYOUT=landscape\|portrait` | Landscape / portrait layout for capture |
| `ZHISHI_UPDATE=checking\|uptodate\|downloading\|ready\|failed` | Update state for capture |
| `ZHISHI_CAPTURE=out.bmp` | Render a single frame off-screen and exit |
| `ZHISHI_SCALE=2` | Capture scale factor (1–4) |
| `ZHISHI_NO_UPDATE=1` | Skip the update check at launch |
| `ZHISHI_NO_HOLIDAY=1` | Skip fetching online holiday data at launch |
| `ZHISHI_CLOCK_DLL=path.dll` | Override the clock DLL path |

## Custom Development

Custom work is welcome — new features, UI changes, branded builds or similar Windows desktop utilities (tray-resident, taskbar, internal tools). Contact:

- Email: [450287549@qq.com](mailto:450287549@qq.com)
- Issues: [open an issue](https://github.com/Mad-hu/zhishi-calendar/issues)

## Sponsor

If you find this useful, you can buy the author a coffee. **Completely voluntary, does not affect any functionality and grants no extra benefits.** QR codes are shown only in this README; the in-app "Project home" button merely opens this repository.

| WeChat | Alipay |
| :-: | :-: |
| <img src="docs/sponsor_wechat.png" width="220" alt="WeChat QR"> | <img src="docs/sponsor_alipay.png" width="220" alt="Alipay QR"> |

## Known Limitations

- Windows 10 / 11 x64 only; on Windows 11 only click handling is taken over (clock appearance unchanged); XP / 7 / 8 are not supported.
- Holiday data follows State Council notices; it is cached / fetched from `data/holidays.json`, and years not covered offline fall back to weekend rules.
- IP-based location may differ from the actual position; pick a city manually in Settings.
- Weather comes from third-party free APIs; on network failure the last cached result is shown marked as stale; if nothing was ever fetched, an error with retry is shown.
- Auto update requires access to GitHub Releases; the updated binary is still unsigned and may trigger SmartScreen.
- Settings and the weather dialog are portrait pages and may exceed the screen on very short displays with high scaling.

## License

[MIT](LICENSE) © 2026 Mad-hu

UI and icons are original to this project; third-party dependency licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
