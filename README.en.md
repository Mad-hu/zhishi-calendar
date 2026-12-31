[简体中文](README.md) · **English**

# Zhishi Calendar (知时日历)

A lightweight native Windows desktop calendar one click on the taskbar clock away: **lunar dates & solar terms · statutory holidays · Chinese almanac · live weather · todos & due reminders · hourly chime · full appearance customization** — and **you can just tell your AI to add todos, switch color presets or change settings in one sentence**. Plain local JSON files your AI tools can read and edit. Brand mark "Zhi Zhong Cang Shi": a vermilion paper card hiding "时" (time) inside the character.

**Windows 10 / 11 x64 · Rust native (a few MB) · No ads · No account · No telemetry · MIT**

[![Release](https://img.shields.io/github/v/release/Mad-hu/zhishi-calendar?label=release)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64-blue)](https://github.com/Mad-hu/zhishi-calendar/releases)
[![Language](https://img.shields.io/badge/language-Rust-orange)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)

## Let Your AI Manage Your Calendar in One Sentence

No menus, no shortcuts to memorize — hand `skills/zhishi-calendar/` to Claude Code / Cursor / WorkBuddy and just talk:

> **You**: Add a project meeting reminder every Monday at 2:30 PM with popup + sound, switch the accent preset to Vermilion, and enable the hourly chime from 8:00 to 22:00.
>
> **AI**: Done — Zhishi Calendar is updated:
>
> | Item | Details |
> | --- | --- |
> | New reminder | 项目周会 · starting 2026-12-28 · every Monday 14:30 · popup + sound |
> | Accent preset | Vermilion (`accent_preset: "vermilion"`) |
> | Hourly chime | On, 08:00–22:00, sound "wood" |
>
> Written to `notes.json` / `config.json` and a reload signal was broadcast — the change is live on your desktop right now.

More natural-language examples:

| You say | The AI does |
| --- | --- |
| "Add a yearly reminder for my mom's lunar birthday (2nd day of the 12th lunar month)" | Creates a lunar anniversary (`cal:"lunar"`, `repeat: yearly`) |
| "What are my todos for tomorrow?" | Reads `notes.json` and lists due items and completion status |
| "Mark today's todo as done" | Writes the `done` record; the calendar badge count drops instantly |
| "Switch to dark theme + Ink preset, set the weather city to Chengdu" | Updates `config.json` and broadcasts reload — takes effect immediately |
| "Chime from 9 to 18 only, using my custom audio" | Updates `chime` hours, sound preset and local audio path |

**Why it works**: Zhishi Calendar keeps all settings and notes as local JSON and does **zero background polling**; after the AI edits files it fires a local window message (`ZhishiCalendarReload`), and running instances reload within milliseconds — no restart, no network, data never leaves your PC. See "Open Data for AI" below for the field schema and script reference.

## Feature Preview

### 1. Calendar · Lunar & Solar Terms · Almanac · True Rounded Transparency

Gregorian/lunar dates, 24 solar terms, statutory holiday rest/work badges, and local almanac calculations. Light/dark follows Windows automatically; click the taskbar clock to toggle (right-click for the menu). DirectComposition per-pixel alpha rounded corners look identical on Windows 10 and 11, with a 1px border that stays legible over light wallpapers.

| Light theme (portrait) | Dark theme (portrait) |
| :-: | :-: |
| <img src="docs/screenshots/main.png" width="265" alt="Light main panel"> | <img src="docs/screenshots/main-dark.png" width="265" alt="Dark main panel"> |

### 2. Appearance: Mode · Presets · Text · Background · Material · Opacity

**Settings → Appearance** gathers all personalization on one page (the permanent **palette icon** next to the settings gear jumps straight there), in five blocks:

- **Appearance mode**: a four-way switch `Auto` (follow system) / `Light` / `Dark` / `Custom`, in the same card as **9 preset accent dots** (Default / Vermilion / Celadon / Ink / Lavender / Amber / Sakura / Ocean / Sandalwood). Click a dot to re-theme everything; the selected dot gets a ring and ✓ and the current name shows at the top right. Standard modes (Auto / Light / Dark) only follow the preset; changing any text color, text size or opacity switches to Custom automatically, keeping a light/dark base, and the mode caption lists how many overrides are saved. Switching back to a standard mode keeps your overrides dormant.
- **Text**: **6 text roles** (Heading 1 / Heading 2 / Body / Accent / Special / Muted) each with a swatch showing its color and alpha; click one to open a **color picker** with a saturation-value square, hue bar, alpha bar, `#RRGGBB` and alpha % inputs, plus "Follow theme" (clear the override) and "Done". Below it, a **text size** slider (90–115 %).
- **Custom background**: up to 6 local images (`N/6` in the title), click a thumbnail to switch, × to delete, "＋ Add image" at the end; the main panel and notes window follow along with an adaptive light/dark veil, and a **0–100 % strength slider** previews live while dragging and saves on release; once a custom background is active, secondary text and out-of-month dates are automatically boosted for contrast so they stay readable over bright image areas.
- **Material**: the **Liquid Glass** toggle (off by default) works without a custom background — every surface switches to frosted glass with a pointer-following specular highlight (main panel, settings cards and popovers, notes window and reminder popups, weather hover card and detail dialog). With a background image, the strength slider blends from fully frosted (0 %) to crisp clear glass (100 %).
- **Opacity**: **page background opacity** (main and settings backdrops let the desktop show through) and **card opacity** (every card's base fill) sliders from 0 to 100 %, live preview, saved on release, stacking with glass and background images.

AI scripts can set `accent_preset`, `style_colors`, `custom_base`, `style_text_size`, `style_bg_alpha`, `style_card_alpha`, `skin`, `skin_images`, `skin_level_pct` and `glass` (legacy configs that wrote a preset name into `skin` migrate to `accent_preset` automatically).

<p align="center"><img src="docs/screenshots/settings-appearance.png" width="265" alt="Appearance settings page"> &nbsp; <img src="docs/screenshots/color-picker.png" width="265" alt="Text color picker"></p>

**Tuned well, it looks stunning** — captured with the bundled aurora-lake demo image (`docs/backgrounds/aurora-demo.jpg`) as custom background, dark appearance, strength 80 % and **Material → Liquid Glass** on: the whole panel turns into a frosted "water surface" with the aurora, peaks and reflections glowing through the cards, while the calendar and cards float on top like droplets.

<p align="center">
  <img src="docs/screenshots/main-glass.jpg" width="265" alt="Liquid Glass + custom background: portrait main panel">
  &nbsp;&nbsp;
  <img src="docs/screenshots/appearance-glass.jpg" width="265" alt="Liquid Glass + custom background: appearance settings">
</p>
<p align="center"><img src="docs/screenshots/landscape-glass.jpg" width="620" alt="Liquid Glass + custom background: landscape layout"></p>

### 3. Side-by-side Landscape Layout

Switches automatically when vertical screen space is tight (or lock Portrait / Landscape in Settings): time, weather and almanac on the left, full calendar on the right; the settings page also adapts into two columns.

<p align="center"><img src="docs/screenshots/landscape.png" width="620" alt="Landscape layout"></p>

### 4. Live Weather & Forecast Details

Auto IP location or city search. Hover the weather area for conditions (feels-like, humidity, wind, UV, 3-day trend); open details for hourly and 7-day forecasts. Offline falls back to cached data marked as stale.

| Weather hover card | Weather detail dialog |
| :-: | :-: |
| <img src="docs/screenshots/weather-hover.png" width="245" alt="Weather hover card"> | <img src="docs/screenshots/weather-detail.png" width="390" alt="Weather detail dialog"> |

### 5. Notes Plugin: Todos / Reminders / Anniversaries / Memos

Dedicated icons and status tags per type, lunar dates and recurring schedules. Smooth Chinese IME input, `Ctrl+A/C/X/V` and selection editing; taller multiline auto-wrapping note field (`Enter` saves, `Enter` inside the note box adds a newline). The notes window also supports rounded transparent corners and custom background images.

| Notes list (type icons / tags / complete button) | New note (multiline auto-wrapping) |
| :-: | :-: |
| <img src="docs/screenshots/events-list.png" width="295" alt="Notes list"> | <img src="docs/screenshots/events-edit.png" width="295" alt="New note"> |

### 6. Calendar Integration & Due Reminders

Unfinished-count badges on dates; hover a date to preview its items, double-click or click the badge to jump to the notes window. Due items pop up a standalone rounded topmost reminder (snooze 10 min / done / dismiss) with sound and Windows toast notifications, plus hourly chime and custom sounds.

| Hover a date to preview items | Due reminder popup |
| :-: | :-: |
| <img src="docs/screenshots/evtip.png" width="235" alt="Date hover summary"> | <img src="docs/screenshots/reminder-popup.png" width="265" alt="Reminder popup"> |

### 7. Feature Settings · Data Reload · Auto Update

Notes plugin loads on demand (unloaded from memory when off). Chime hours, built-in sounds and custom local audio preview in one card. Separate reload buttons for settings vs. notes, plus one-click access to the data folder and AI skill docs. About page shows the same vector brand mark as the app icon; updates download and verify in the background and apply via "Update now".

| Settings → Features | Settings → About (Auto Update) |
| :-: | :-: |
| <img src="docs/screenshots/settings-features.png" width="235" alt="Features settings"> | <img src="docs/screenshots/about.png" width="235" alt="About and updates"> |

## Open Data for AI (JSON + Skills)

- **Plain JSON files**: `data\config.json` (settings) and `data\notes.json` (notes) sit next to the executable (UTF-8, deep-merged partial config updates, `style_colors` is replaced wholesale so keys can be removed; falls back to `%APPDATA%\ZhishiCalendar` if read-only — fresh portable copies never pull in old system data).
- **Zero background file polling, three ways to apply**: edits made via the bundled script broadcast `ZhishiCalendarReload` so running instances reload immediately; manual file edits apply via the **Reload config / Reload notes** buttons, `zhishi-calendar.exe --reload` / `zhishi_notes.py notify`, or restarting the app. Corrupted JSON never crashes or wipes memory (backed up as `*.external.bak`).
- **Hand it to your AI tool**: point Claude Code / Cursor / WorkBuddy to `skills\zhishi-calendar\` (self-contained `SKILL.md` plus `scripts\zhishi_notes.py`, stdlib only, zero network). Subcommands: `list` / `add` / `update` / `done` / `delete` / `config` / `path` / `validate` / `notify` (see `--help`; global `--no-notify` goes before the subcommand). Natural examples: `add a weekly Monday 14:30 meeting reminder`, `lunar birthday on the 2nd day of the 12th lunar month every year`, `switch the accent preset to vermilion`, `turn on liquid glass with this image as the background`, `make accent text orange and cards semi-transparent` — the agent picks the subcommand and broadcasts the reload itself.
- **Settings via one line**: `python zhishi_notes.py config set accent_preset=vermilion theme=dark chime.on=true chime.from=8 chime.to=22 chime.sound=wood` (dot notation for nested chime fields; supported keys: `mode` `city` `auto_start` `tray_icon` `theme` `custom_base` `layout` `events_enabled` `default_time` `accent_preset` `skin` `skin_file` `skin_images` `skin_level` `skin_level_pct` `glass` `style_colors` `style_text_size` `style_bg_alpha` `style_card_alpha` `chime.*`; custom text color example: `style_colors={"accent":"#ff8800"}`; writing only text color / text size / alpha values switches to custom appearance automatically, no need to also set `theme=custom`).
- **Skill marketplace**: this skill is also listed free on [Agensi](https://www.agensi.io/skills/zhishi-calendar-chinese-calendar-reminders), discoverable from Claude / Cursor and other connected AI agents; the in-repo `skills\` copy stays available and equivalent.

> Note: the desktop app UI is Simplified Chinese (it is built for Chinese-reading users); the data files, script and this documentation are fully usable by any AI agent.

## Download & Install

Grab the latest build from [Releases](https://github.com/Mad-hu/zhishi-calendar/releases):

- **Installer (recommended)**: run `ZhishiCalendar-<version>-Setup-x64.exe` (installs to `%LOCALAPPDATA%\Programs\ZhishiCalendar`, no admin rights needed).
- **Portable zip**: extract `ZhishiCalendar-<version>-windows-x64.zip` and run the exe; keep `zhishi-calendar.exe`, `zhishi_clock.dll`, `plugins\` and `skills\` together.

Quick notes:

- Starts silently with Windows by default (turn off in **Settings → General**; tray icon visibility is there too — taskbar clock click still works when hidden). Exit via right-click on the clock/tray icon → **Exit**.
- Unsigned binaries may show SmartScreen on first run — choose **More info → Run anyway**. SHA-256 hashes are in `SHA256SUMS.txt`.
- Windows 10 / 11 x64 (tested on Win10 and Win11 23H2): Win10 gets a two-line custom clock, Win11 keeps the native look with click takeover. IP-based city estimation can be overridden in Settings.

## Common Actions

| Action | Result |
| --- | --- |
| Left / right-click taskbar clock (or tray icon) | Toggle panel / Show · Settings… · Exit menu |
| Double-click date / click badge / click ✎ | Open notes window (double-click a date to create an item for it) |
| Click palette icon in titlebar | Open Settings → Appearance directly to change presets, text colors, backgrounds or opacity |
| Notes editor keys | `Enter` save (newline inside note field), `Esc` cancel/back, `Ctrl+A/C/X/V`, `Shift+Arrow` or drag selection |
| Calendar keys | `←` / `→` month, `↑` / `↓` week, `T` today, `Esc` close popup/settings or hide panel |
| Click outside the panel | Hide the main panel |

## Privacy & Data Sources

- **Network only for essential data**: [Open-Meteo](https://open-meteo.com/) weather (fallback [wttr.in](https://wttr.in/), coordinates only, no API key) and city search; [ipwho.is](https://ipwho.is/) IP geolocation; `data/holidays.json` fetched once when cache is missing; updates via GitHub Releases (SHA-256 verified).
- **Local computation & storage**: lunar/solar terms/almanac computed locally by [tyme4rs](https://crates.io/crates/tyme4rs) 1.5; autostart uses `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; cache in `%LOCALAPPDATA%\ZhishiCalendar\`. No ads, analytics SDK or accounts, and no other network traffic.

## Build from Source

Requires Rust 1.100+ (MSVC toolchain, edition 2024) and Visual Studio Build Tools (static CRT configured via `.cargo/config.toml`).

```powershell
# Build all three (or run python tools/package.py to build and package in one step)
cd zhishi-clock;    cargo build --release; cd ..
cd zhishi-events;   cargo build --release; cd ..
cd zhishi-calendar; cargo build --release; cd ..

# Runtime layout: zhishi-calendar.exe and zhishi_clock.dll side by side,
# plugin at plugins\zhishi-events.dll, skills\ next to the exe

# Tests & release gate
cd zhishi-calendar; cargo test --locked; cd ..
cd zhishi-events;   cargo test --locked; cd ..
python tools\smoke.py                                  # 100-state offscreen render smoke test
python tools\e2e_test.py --report dist/e2e-report.json # 19 real-process mouse/keyboard E2E scenarios
python tools\release_gate.py verify --tag v1.2.0      # Verify signed Code Review + E2E release gate

# Packaging & README screenshots (Inno Setup 6.5+ for installer, INNO_SETUP_HOME to override)
python tools\package.py            # dist\: Setup exe, zip, SHA256SUMS.txt, update.json
python tools\capture_screenshots.py # requires pip install pillow
```

**Release gate**: pushing a `v*` tag runs `release.yml`, which refuses to publish unless `docs/release-gates/<tag>.json` matches the exact `code_digest` of the code tree (recording passed Code Review and E2E report hashes) and CI re-runs unit tests, smoke tests and real-process E2E before and after packaging. Any code change after sign-off invalidates the gate.

**Project layout**:
```text
zhishi-calendar/  Main app (custom UI, calendar, weather, tray, updater)   zhishi-clock/  Taskbar clock DLL
zhishi-events/    Notes plugin DLL                                          skills/        AI skill & scripts
tools/            Package, smoke, E2E, release gate & screenshot scripts  installer/     Inno Setup script
data/             Online holidays.json                                     docs/          Screenshots, gates, QR codes
```

Handy debug env vars: `ZHISHI_SHOW=1` (show on launch), `ZHISHI_MOCK=1` (offline mock weather), `ZHISHI_DATA=<dir>` (isolated data dir), `ZHISHI_OPEN_EVENTS=1` (open notes on launch). Offscreen capture `ZHISHI_CAPTURE` options: see `tools/smoke.py` and `tools/capture_screenshots.py`.

## Custom Work, Sponsor & License

- **Custom development**: feature tweaks, branded UI or similar Windows desktop utilities — email [450287549@qq.com](mailto:450287549@qq.com) or open an [Issue](https://github.com/Mad-hu/zhishi-calendar/issues).
- **Sponsor**: voluntary coffee tip, does not affect functionality or grant extra benefits:

<p align="center">
  <img src="docs/sponsor_wechat.png" width="150" alt="WeChat QR"> &nbsp;&nbsp;&nbsp;
  <img src="docs/sponsor_alipay.png" width="150" alt="Alipay QR"><br>
  <sub>WeChat · Alipay (voluntary only)</sub>
</p>

[MIT](LICENSE) © 2026 Mad-hu · UI and icons original to this project; third-party licenses in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
