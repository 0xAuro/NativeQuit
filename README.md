<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit Logo" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Standalone <a href="https://github.com/letilav0/VISE">VISE</a> plugin that adds a <strong>Quit Game</strong> button to the Pause Menu with Save and Quit, 20 localized exit backgrounds with live previews, adaptive controller icons, and 13 languages.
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

## Install

Requires Windows 10 or 11 x64 and [VISE](https://github.com/letilav0/VISE) (`v1.2.0+` recommended, `v1.1.0+` minimum, ABI 1.10 or newer). Uses zero memory hooks or hardcoded game RVAs.

1. Download `NativeQuit-vX.Y.Z.zip` from [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extract `NativeQuit.asi` and `NativeQuit.ini` into your `plugins/` folder.
3. Launch the game and select **Quit Game** in the Pause Menu, or open Pause Menu, VISE Plugins, Native Quit to customize backgrounds and options live.

## Features

- **Save and Quit.** Opens the game's full-screen exit prompt to save before closing, quit without saving, or cancel. Waits until VISE confirms the autosave finished, and stays open with a notice if saving is blocked during a mission.
- **20 localized exit backgrounds.** Rotates through 20 game silhouettes with matching purple or blue backdrop themes without repeating until the pool finishes. Choose which backgrounds stay in rotation and preview each one live in the Backgrounds tab.
- **Instant quit.** Skip the confirmation prompt in settings if you prefer closing right away.
- **Any input.** Full controller, mouse, and keyboard support with automatic icons for Xbox, PlayStation, Nintendo Switch, and keyboard or mouse.
- **Clean shutdown.** Exits cleanly like Alt+F4 without leaving the process stuck in the background, works with Frame Generation overlays, and falls back to a drawn panel if full-screen alerts are unavailable.
- **13 languages.** Matches your in-game language automatically across English, French, German, Italian, Spanish, Portuguese, Polish, Russian, Korean, Japanese, Simplified Chinese, Traditional Chinese, and Turkish, or pick one manually in settings.
- **Update alerts.** Optional startup notifications when a newer version of NativeQuit or VISE is available.

## In-game settings

All options update live under Pause Menu, VISE Plugins, Native Quit and save automatically to `NativeQuit.ini`.

| Tab | Options |
| --- | --- |
| General | Save before quit, skip confirmation, full-screen alert style, random or static background mode, language override, startup update and VISE version alerts |
| Backgrounds | Toggle any of the 20 named exit silhouettes in or out of random rotation with a live hover preview card |

> [!NOTE]
> Manual edits to `NativeQuit.ini` also hot-reload while the game runs; every key is documented in [NativeQuit.ini.example](NativeQuit.ini.example). Logs go to `NativeQuit.log` next to the plugin.

## Releases

See [CHANGELOG.md](CHANGELOG.md) for the full release history.

## Build from source ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Requires [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Rename `target\release\NativeQuit.dll` to `NativeQuit.asi`, copy `NativeQuit.ini.example` to `NativeQuit.ini`, and place both in `plugins/`.

## Credits

- NativeQuit development, Pause Menu UI, and localization by [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) for the host plugin loader and GameUI page API (see [THIRD-PARTY.txt](THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) by Ahmet Dedeler (MIT OR Apache-2.0) for runtime Gfx10 detiling and BC7/BC1 texture preview decoding (see [THIRD-PARTY.txt](THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adapted via [@thyaguster](https://github.com/thyaguster) (MIT), for controller and keyboard icons.

## License

GPL-3.0-or-later. Not affiliated with the game's rights holder. This repository ships no game files, assets, saves, or proprietary SDK binaries. See [LICENSE](LICENSE).
