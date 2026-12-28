[简体中文](README.md) · **English**

# Zhishi Calendar (知时日历)

A lightweight native Windows desktop calendar one click on the taskbar clock away: **lunar dates & solar terms · statutory holidays · Chinese almanac · live weather · todos & due reminders · hourly chime** — with plain-JSON data your AI tools can read and edit.

**Windows 10 / 11 x64 · Rust (a few MB total) · No ads · No account · No telemetry · MIT**

[![Release](https://img.shields.io/github/v/release/Mad-hu/zhishi-calendar?label=release)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64-blue)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

<p align="center">
  <img src="docs/screenshots/main.png" width="310" alt="Zhishi Calendar light theme">
  &nbsp;&nbsp;
  <img src="docs/screenshots/main-dark.png" width="310" alt="Zhishi Calendar dark theme">
</p>
<p align="center"><sub>Light and dark themes follow Windows automatically, with portrait and side-by-side layouts</sub></p>

## Features

- **Taskbar clock takeover**: left-click the taskbar clock (or tray icon) to toggle the panel; right-click for the menu (Show / Settings… / Exit). On Windows 10 it also replaces the clock text with two lines (time + weekday/date) adapted to the taskbar theme; on Windows 11 the native clock look is kept and only the click behavior is taken over. The clock is restored on exit.
- **Monthly calendar**: Gregorian / lunar dates, 24 solar terms, statutory holiday 「休 / 班」 (rest / work) badges (including adjacent-month cells), quick year / month picker.
- **Almanac (黄历)**: suitable / avoid activities, day officer, clash, Nayin, fetal spirit, constellation, Pengzu taboos, etc.
- **Weather**: current conditions plus hourly / 7-day forecast; automatic IP-based location or city search; hover the weather area to expand a detail card. Powered by Open-Meteo with wttr.in as fallback, no API key. The last successful result is cached locally so offline use shows the cached data marked as stale.
- **Dark mode**: Appearance option 「自动 / 浅色 / 深色」 (Auto / Light / Dark); Auto follows the Windows light/dark setting in real time.
- **Layout**: choose Auto / Portrait / Landscape in Settings (applied immediately). In Auto mode, a small available screen height (e.g. 1366×768 at 125% scaling) switches to a two-column layout — time & almanac on the left, full calendar on the right. In Landscape mode the Settings page keeps the wide width and lays out its content in two columns; the window height fits its content and remains scrollable when needed.
- **Notes & reminders plugin (new in 1.1.8, on-demand DLL)**: todos / reminders / anniversaries / memos with lunar dates, six repeat modes (daily, every N days, weekly, monthly, yearly, hourly) and per-occurrence completion. Unfinished-count badges on calendar cells, hover a date for a summary tooltip, double-click a date or click a badge to open the notes window.
- **Due reminders & hourly chime**: standalone square-cornered reminder popup (snooze 10 min / done / dismiss), sound plus Windows toast notification; hourly chime with hour range, three built-in sounds and custom local audio (mp3/wav/m4a) with preview/stop, plus a default reminder time for all-day items.
- **Smooth Chinese IME input & multiline editing**: IME composition messages no longer stall on vertical-sync Present (<1ms key response); full space/backspace/Delete, Ctrl+A/C/X/V, selection highlight and mouse drag, plus a taller multiline auto-wrapping note field with Enter for newline and preserved line breaks on paste.
- **Open data & AI skill (new in 1.1.8)**: `config.json` (settings) and `notes.json` (notes) are plain UTF-8 JSON in `data\` next to the executable (falls back to `%APPDATA%\ZhishiCalendar` when the folder is read-only). After external tools write via the bundled `zhishi_notes.py`, the script automatically broadcasts the `ZhishiCalendarReload` window message so all running calendar instances reload within milliseconds (zero background polling; or run `zhishi-calendar.exe --reload` / `zhishi_notes.py notify` after manual edits). There is no background file polling: without a signal, changes take effect on next startup or via the separate "重载配置" (reload config.json only) and "重载待办数据" (reload notes.json only) buttons in Settings → Features (partial config objects are deep-merged). Invalid JSON never crashes the app or wipes data (backed up to `*.external.bak` before overwrite). Bundled `skills/zhishi-calendar/SKILL.md` and `scripts/zhishi_notes.py` let tools like Claude Code / Cursor / WorkBuddy read and edit your notes and settings directly.
- **Auto update**: checks for a newer release in the background after launch, downloads and verifies it (SHA-256); when ready, **Settings → About → Software Update** shows an "Update now" button that hands over to a small updater helper which replaces files after the app exits and restarts it — never silently replacing the running binary.
- **Settings & autostart**: start with Windows (on by default, can be disabled); system tray icon can be toggled in Settings → General (taskbar clock left/right click still works when hidden); single instance, starts silently.

## Screenshots

**Notes & reminders (v1.1.8)**

| Notes list: four type icons, inline status tags, centered action button | New note: multiline auto-wrapping notes |
| :-: | :-: |
| <img src="docs/screenshots/events-list.png" width="340" alt="Notes list"> | <img src="docs/screenshots/events-edit.png" width="340" alt="New note editor"> |

**Calendar integration · reminder popup · layout**

| Hover a date to preview today's items | Square-cornered reminder popup | Side-by-side landscape layout |
| :-: | :-: | :-: |
| <img src="docs/screenshots/evtip.png" width="230" alt="Date hover summary"> | <img src="docs/screenshots/reminder-popup.png" width="270" alt="Reminder popup"> | <img src="docs/screenshots/landscape.png" width="300" alt="Landscape layout"> |

**Settings · Features (plugin switch, hourly chime & one-click data / AI skill folders)**

<p align="center"><img src="docs/screenshots/settings-features.png" width="340" alt="Features settings"></p>

## Download & Install

Get the latest version from [Releases](https://github.com/Mad-hu/zhishi-calendar/releases):

**Option 1 — Installer (recommended)**

1. Run `ZhishiCalendar-<version>-Setup-x64.exe`;
2. Follow the wizard (default directory `%LOCALAPPDATA%\Programs\ZhishiCalendar`, no admin rights required); Start-menu / desktop shortcuts and an uninstall entry are created;
3. The app starts silently in the tray; click the taskbar clock or tray icon to open the panel;
4. New versions are checked and downloaded in the background; click **Update now** in **Settings → About → Software Update**. The running instance exits gracefully before files are replaced.

**Option 2 — Portable zip**

1. Download and extract `ZhishiCalendar-<version>-windows-x64.zip`;
2. Keep the extracted folder structure intact (`zhishi-calendar.exe`, `zhishi_clock.dll`, `plugins\` notes plugin, `skills\` AI docs) and run the exe;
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

- Settings and notes live in the local data directory: `data\` next to the executable by default (`%LOCALAPPDATA%\Programs\ZhishiCalendar\data\` for the installer), falling back to `%APPDATA%\ZhishiCalendar\` when that folder is not writable. `config.json` holds settings (weather mode, city, autostart, appearance, layout, chime, plugin switch); `notes.json` holds the notes data.
- `skills\zhishi-calendar\` next to the executable is an AI skill (`SKILL.md` plus `scripts\zhishi_notes.py`) that other AI tools can use to read and edit the notes and settings.
- Cache and downloads live in `%LOCALAPPDATA%\ZhishiCalendar\`: `wx\` (weather cache), `holidays.json` (holiday cache), `update\` (update package & helper).
- No ads, no analytics SDK, no tracking, no account system; no network requests other than weather / city search / holidays / update check.
- "Start with Windows" uses the per-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` key and can be disabled in Settings.

## Build from Source

Requirements: Rust 1.100+ (MSVC toolchain, edition 2024) and Visual Studio Build Tools (C++ workload). Static CRT is enabled via `.cargo/config.toml`; the binaries do not need the VC++ redistributable.

```powershell
# 1. Build the taskbar clock module (produces zhishi_clock.dll)
cd zhishi-clock
cargo build --release

# 2. Build the notes plugin (produces zhishi_events.dll; packaged as plugins/zhishi-events.dll)
cd ..\zhishi-events
cargo build --release

# 3. Build the main app (produces zhishi-calendar.exe)
cd ..\zhishi-calendar
cargo build --release

# 4. Run layout: zhishi-calendar.exe + zhishi_clock.dll side by side, plugin at plugins\zhishi-events.dll,
#    plus skills\ next to the exe (or point ZHISHI_EVENTS_DLL at the plugin DLL)
```

### Test & Package

```powershell
# Unit tests (app + notes plugin)
cd zhishi-calendar; cargo test --locked; cd ..
cd zhishi-events; cargo test --locked; cd ..

# Off-screen render smoke test (54 UI states, no clock hook, no network; build release first)
python tools\smoke.py

# Real-process E2E test (isolated portable sandbox, tray visibility, split reload buttons,
# AI script + broadcast signal reload, typing & saving in notes window, landscape 2-column, single instance)
python tools\e2e_test.py --report dist/e2e-report.json

# Release gate: releases are blocked unless a signed-off Review + E2E gate file matches current code_digest
python tools\release_gate.py verify --tag v1.1.9

# Regenerate README screenshots (requires pip install pillow)
python tools\capture_screenshots.py

# Package: zip + SHA256SUMS.txt + update.json + Inno Setup installer
python tools\package.py
```

Artifacts are written to `dist\`: `ZhishiCalendar-<version>-windows-x64.zip`, `ZhishiCalendar-<version>-Setup-x64.exe`, `SHA256SUMS.txt`, `update.json`.
Set `INNO_SETUP_HOME` or install Inno Setup to `Program Files\Inno Setup 7`; pass `--no-installer` to build only the zip.
Pushing a `v*` tag runs `release.yml` behind a strict release gate: `docs/release-gates/<tag>.json` (with passed Code Review record, E2E report hash and matching `code_digest`) must exist and match the tag version. The pipeline verifies the gate before building, re-runs unit tests, the 54-state smoke suite and the full E2E suite on CI, then verifies the gate again with the fresh CI E2E report before calling GitHub Release (notes generated by `tools/release_notes.py`). Any code change after sign-off invalidates the gate.

### Project Layout

```
zhishi-calendar/   Main app: custom-drawn UI (windows-rs), calendar data, weather, updater, tray
zhishi-clock/      Taskbar clock injection DLL (SetWindowsHookEx + clock window subclassing)
zhishi-events/     Notes plugin DLL: todos / reminders / anniversaries / memos, repeats and lunar dates
skills/            AI skill docs and helper script for reading / editing notes.json and config.json
installer/         Inno Setup script and installer usage notes
data/              Data served from the repo (holidays.json: statutory holidays)
tools/             Packaging (package.py), smoke (smoke.py), E2E (e2e_test.py), release gate (release_gate.py) & notes/screenshot scripts
docs/              README screenshots, release gate sign-offs (release-gates/) and sponsor QR codes
.github/workflows/ CI (build all 3 crates, unit tests, off-screen smoke, E2E) and gated release workflow
```

### Debug Environment Variables

| Variable | Purpose |
| --- | --- |
| `ZHISHI_SHOW=1` | Show the panel right after launch (default: silent) |
| `ZHISHI_MOCK=1` | Use fixed weather data for offline debugging |
| `ZHISHI_DATA=<dir>` | Use a custom data / cache directory (skips autostart registry writes) |
| `ZHISHI_OPEN_EVENTS=1` | Open the notes window right after launch |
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
| `ZHISHI_EVENTS=1` | Load the notes plugin and fill badges for off-screen capture |
| `ZHISHI_EVENTS_DLL=path.dll` | Override the notes plugin DLL path |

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
- On Windows 11 only click handling on the taskbar clock is taken over (appearance unchanged); unsigned builds may still trigger SmartScreen after auto-update.

## License

[MIT](LICENSE) © 2026 Mad-hu

UI and icons are original to this project; third-party dependency licenses are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
