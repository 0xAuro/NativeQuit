<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit Logo" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Standalone <a href="https://github.com/letilav0/VISE">VISE</a> plugin that adds a <strong>Quit Game</strong> button to the Pause Menu with Save and Quit, 20 exit backgrounds with live previews, adaptive controller icons, and 13 languages. Every option updates live from the Pause Menu.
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

<p align="center">
  <strong>English</strong> | <a href="docs/i18n/README.fr.md">Français</a> | <a href="docs/i18n/README.de.md">Deutsch</a> | <a href="docs/i18n/README.it.md">Italiano</a> | <a href="docs/i18n/README.es.md">Español</a> | <a href="docs/i18n/README.pt.md">Português</a> | <a href="docs/i18n/README.pl.md">Polski</a><br>
  <a href="docs/i18n/README.ru.md">Русский</a> | <a href="docs/i18n/README.ko.md">한국어</a> | <a href="docs/i18n/README.ja.md">日本語</a> | <a href="docs/i18n/README.zh.md">简体中文</a> | <a href="docs/i18n/README.zh-tw.md">繁體中文</a> | <a href="docs/i18n/README.tr.md">Türkçe</a>
</p>

## Install

Requires Windows 10 or 11 x64 and [VISE](https://github.com/letilav0/VISE) `v1.3.0+` recommended, or `v1.1.0+` minimum with ABI 1.10 or newer.

1. Download `NativeQuit-vX.Y.Z.zip` from [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extract `NativeQuit.asi` and `NativeQuit.ini` into your `plugins/` folder.
3. Launch the game and select **Quit Game** in the Pause Menu, or open Pause Menu, VISE Plugins, Native Quit to customize backgrounds and options live.

## Features

### Save and quit

Selecting **Quit Game** opens the game's full-screen exit prompt with **Save and quit**, **Quit without saving**, and **Cancel**.

- **Verified autosave.** **Save and quit** triggers an autosave and waits until VISE confirms the save finished before closing. If saving is blocked during a mission, the game stays open and lets you know.
- **Unsaved confirmation.** **Quit without saving** dims the exit screen behind a quick **YES** or **NO** check. You can also turn off **Save Before Quit** for the classic prompt, or turn on **Skip Confirmation** to close right away.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/pause-menu-entry.png" alt="Quit Game entry inside the in-game Pause Menu" width="100%"><br>
      <sub><b>Pause Menu entry.</b> Adds Quit Game directly to the Pause Menu, or inside VISE Plugins on older VISE builds.</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/confirm-modal.jpg" alt="Full-screen Exit Game screen with Save and Quit, Quit Without Saving, and Cancel buttons" width="100%"><br>
      <sub><b>Full-screen Save and Quit.</b> Saves before closing, quits without saving, or cancels on the game's alert screen.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="assets/quit-without-saving-confirm.jpg" alt="Dimmed exit alert with bottom Quit Without Saving confirmation bar" width="100%"><br>
  <sub><b>Unsaved exit confirmation.</b> Choosing Quit without saving dims the alert behind a second check with live controller or keyboard prompts.</sub>
</p>

> [!IMPORTANT]
> Save and Quit waits for VISE to confirm the autosave write before closing the game. On unsupported VISE builds without save-write tracking, Save and Quit refuses to exit instead of risking unsaved progress.

---

### Exit backgrounds and live preview

NativeQuit rotates through 20 game backdrops without repeating until the active pool finishes, or pins one static background. Hovering any background in settings shows a live preview decoded from your local game files, and this repository ships no game textures.

1. Barbed-Wire Fence (Pink)
2. Palm Trees (Pink)
3. Heels & Cash (Pink)
4. Pool & Flamingo Float (Blue)
5. Heels & Martini (Blue)
6. Flamingos (Blue)
7. Luxury Yacht
8. Supercar
9. City Skyline
10. Beach Umbrellas
11. Overhead Beach
12. Seaplane
13. Art Deco Hotel
14. Martini & Sunglasses
15. Pistol & Bullets
16. Marsh Grass
17. Palm Trees (Purple)
18. Palm Grove (Purple)
19. Palm Fronds
20. Pool Ladder (Blue)

---

### Input, languages, and shutdown

- **Any input.** Works with Xbox, PlayStation, Nintendo Switch, keyboard, and mouse at the same time, with matching button prompts.
- **Clean exit.** Closes the game like Alt+F4 without leaving a stuck background process, works with Frame Generation overlays, and falls back to a drawn panel if full-screen alerts are off or unavailable.
- **13 languages.** Matches the game language automatically, or pick one manually: English, French, German, Italian, Spanish, Portuguese, Polish, Russian, Korean, Japanese, Simplified Chinese, Traditional Chinese, and Turkish.
- **Update alerts.** Optional startup notices when a newer NativeQuit or VISE release is out.

## In-game settings

All options live in 3 Pause Menu tabs under Pause Menu, VISE Plugins, Native Quit on VISE `v1.2.2+`. Changes take effect immediately and save to `NativeQuit.ini`.

| Tab | Options |
| :--- | :--- |
| Quit & Alert | Save Before Quit, Skip Confirmation, Native Full-Screen Alert, Randomize Alert Background, Alert Background |
| Backgrounds | Toggle each of the 20 named backgrounds in or out of random rotation with a live hover preview card |
| Options | Language, Check for Updates, Outdated VISE Warning |

> [!NOTE]
> Manual edits to `NativeQuit.ini` also hot-reload while the game runs. Every key is listed in [NativeQuit.ini.example](NativeQuit.ini.example). Logs write to `NativeQuit.log` next to the plugin.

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

NativeQuit builds on these open-source projects:

- NativeQuit development, Pause Menu UI, and localization by [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) for the host plugin loader and GameUI page API (see [THIRD-PARTY.txt](THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) by Ahmet Dedeler (MIT OR Apache-2.0) for runtime Gfx10 detiling and BC7/BC1 texture preview decoding (see [THIRD-PARTY.txt](THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adapted via [@thyaguster](https://github.com/thyaguster) (MIT), for controller and keyboard icons.

## License

GPL-3.0-or-later. Not affiliated with the game's rights holder. This repository ships no game files, assets, saves, or proprietary SDK binaries. See [LICENSE](LICENSE).
