<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit Logo" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Standalone <a href="https://github.com/letilav0/VISE">VISE</a> plugin that adds a <strong>Quit Game</strong> option with a native-style confirmation modal directly to the in-game Pause Menu across any compatible port.
</p>

---

<div align="center">

[![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/total?label=Total%20Downloads&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases)
[![GitHub Downloads (specific asset, latest release)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/latest/NativeQuit-v0.8.0.zip?displayAssetName=false&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
[![GitHub Release Date](https://img.shields.io/github/release-date/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)
[![GitHub Release Version](https://img.shields.io/github/v/release/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)

[![Mod size](https://img.shields.io/badge/Mod_Size-378.6_KiB-0891b2?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
![GitHub repo size](https://img.shields.io/github/repo-size/0xAuro/NativeQuit?style=for-the-badge)
[![GitHub Issues](https://img.shields.io/github/issues/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/issues)

[![GitHub License](https://img.shields.io/github/license/0xAuro/NativeQuit?label=License&style=for-the-badge&logo=gnu&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/LICENSE)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-orange?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/rust-toolchain.toml)
[![VISE plugin](https://img.shields.io/static/v1?label=VISE&message=plugin&labelColor=555555&color=8B5CF6&style=for-the-badge)](https://github.com/letilav0/VISE)

</div>

## Disclaimer

GPL-3.0-or-later. Not affiliated with the game's rights holder. This repo ships no game files, assets, saves, or proprietary SDK binaries.

> [!WARNING]
> `.asi` plugins run native code inside the host. Only use mods from sources you trust.

## Compatibility & Requirements

- Windows 10 or 11 x64
- [VISE loader](https://github.com/letilav0/VISE) (`v1.2.0+` recommended; `v1.1.0+` minimum, ABI 1.10+) installed with a working `plugins/` folder
- Any VISE-compatible host runtime (uses zero memory hooks or game RVAs)

## Quick start

### Install ![Static Badge](https://img.shields.io/badge/Easiest-o)

1. Download **`NativeQuit-vX.Y.Z.zip`** from [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extract `NativeQuit.asi` and `NativeQuit.ini` into your host's `plugins/` folder next to your other VISE modules.

No Rust or `cargo` needed.

### Build from source ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Requires [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Rename `target\release\NativeQuit.dll` to `NativeQuit.asi`, copy `NativeQuit.ini.example` to `NativeQuit.ini`, and place both in `plugins/`.

## How to use

- Open the in-game **Pause Menu** and select **Quit Game** (falls back to the **VISE Plugins** list on older VISE versions without top-level entry support).
- Confirm **YES** or **NO** using gamepad (`A`/`Cross`/`B` to quit, `B`/`Circle`/`A` to cancel — icons auto-adapt to Xbox, PlayStation, Nintendo Switch, and keyboard/mouse), mouse (hover, click, or click outside to cancel), or keyboard (`Enter`/`Space` to confirm, `Esc`/`Backspace` to cancel, and Arrow keys/`WASD` to switch choices).
- Confirming sends the game window the same close command as `Alt+F4`; if the title has not finished unloading a few seconds later, the process is ended with `TerminateProcess` so it does not linger without a window.
- When the host does not draw overlays (for example older VISE builds with `frame_gen_compat = safe` before v1.0.1's external Frame Generation overlay), there is no confirmation panel: **Quit Game** follows `save_before_quit` right away (if a save is refused, selecting **Quit Game** a second time quits without saving).
- Edit `check_updates = true` / `false` in `NativeQuit.ini` to toggle the one-shot startup release check.
- Edit `warn_outdated_vise = true` / `false` in `NativeQuit.ini` to toggle the startup warning when the installed VISE version is below this release's minimum.
- Set `skip_confirmation = true` in `NativeQuit.ini` to quit immediately when selecting **Quit Game** without showing the confirmation modal (hot-reloads live).
- `save_before_quit = true` in `NativeQuit.ini` (on by default, hot-reloads live) offers **Save and quit** (selected) alongside **Quit without saving** and **Cancel**: use Left/Right or the mouse to switch between **Quit without saving** and **Save and quit**, confirm with the usual button, or press Back/Esc to cancel. Confirming **Save and quit** triggers the game's autosave in the background and closes the game once VISE confirms the save has been written. If the game refuses to save (during a mission, for example), it stays open and says how to leave anyway. Set `save_before_quit = false` to use the classic two-button **YES** / **NO** quit-without-saving prompt. Needs a VISE build with `VISE::_STORY_SAVE_WRITE_COUNT`.
- `native_alert = true` in `NativeQuit.ini` (on by default, hot-reloads live) displays the game's own full-screen alert backdrop via VISE's GameUI API (zero game RVAs or custom hooks) with dynamic Xbox, PlayStation, Nintendo Switch, and keyboard/mouse button icons. On controller, every option shows its direct shortcut (`A`/`B`/`X` or platform equivalents); on keyboard, use Left/Right arrows with `Enter` and `Esc`. Choosing **Quit without saving** keeps the alert's background and text dimmed behind a bottom **YES** / **NO** confirmation modal (choosing **NO** returns cleanly to the exit screen), and choosing **Save and quit** keeps the native alert up while the game saves. Falls back automatically to the drawn panel when the alert surface is unavailable. `alert_background_random = true` (on by default) shuffles through every enabled picture in `alert_background_pool` (`all`, or a comma-separated list/ranges of `1` to `20`, e.g. `1-6, 8, 12`) without repeating until the pool is exhausted; set `alert_background_random = false` to pin a single static `alert_background` (`1` to `20`). Inside **VISE Plugins -> Native Quit**, every background has a descriptive localized name, its own toggle in the **Backgrounds** tab, and a live preview card rendered on the right when hovering any background row (decoded at runtime from your local game files; zero textures are shipped in this repo).
- Set `language = auto` in `NativeQuit.ini` (default) to follow the language selected in the game, or pin one of `en, fr, de, it, es, pt, pl, ru, ko, ja, zh, zh-tw, tr`. The Pause Menu entry, confirmation panel, and startup alerts are translated into all thirteen, and all of them follow the language within about ten seconds: the game's language is re-read on a script fiber, and the Pause Menu entry is replaced with a newly registered one when the language changes, because the game owns that label.

> [!IMPORTANT]
> `save_before_quit = true` (enabled by default) needs a VISE build with `VISE::_STORY_SAVE_WRITE_COUNT`. Without it, Save and Quit refuses to exit instead of risking unsaved progress.

> [!NOTE]
> The game's own font atlas renders the Pause Menu entry, while the confirmation panel and alerts use VISE's overlay font for Latin/Cyrillic scripts and cached GDI system-font canvases (`Microsoft YaHei UI`, `Microsoft JhengHei UI`, `Yu Gothic UI`, `Malgun Gothic`) for Simplified Chinese, Traditional Chinese, Japanese, and Korean on ABI 1.10+ hosts.

> [!NOTE]
> Diagnostic output is written to `NativeQuit.log` next to the plugin.

## Releases

See [CHANGELOG.md](CHANGELOG.md).

## Credits

- Full-screen alert: [Just Quit](https://github.com/clock-worked/just-quit), Extras Menu by Vausito and [VISE](https://github.com/letilav0/VISE) (MIT, see [THIRD-PARTY.txt](THIRD-PARTY.txt)).
- Runtime UI texture preview decoding (Gfx10 detiling & BC7/BC1 block decode): adapted from [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) by Ahmet Dedeler (MIT OR Apache-2.0, see [THIRD-PARTY.txt](THIRD-PARTY.txt)).
- Button prompt icons: [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adapted via [@thyaguster](https://github.com/thyaguster) (MIT).

## License

Copyright (c) 0xAuro. **GPL-3.0-or-later**. See [LICENSE](LICENSE).
