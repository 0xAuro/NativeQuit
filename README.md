<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="NativeQuit Logo" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Standalone <a href="https://github.com/letilav0/VISE">VISE</a> plugin that adds a <strong>Quit Game</strong> button to the Pause Menu with Save and Quit, 20 localized exit backgrounds with live previews, adaptive controller icons, and 13 languages. Every option updates live from the Pause Menu.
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

Requires Windows 10 or 11 x64 and [VISE](https://github.com/letilav0/VISE) `v1.2.2+` recommended, or `v1.1.0+` minimum with ABI 1.10 or newer.

1. Download `NativeQuit-vX.Y.Z.zip` from [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extract `NativeQuit.asi` and `NativeQuit.ini` into your `plugins/` folder.
3. Launch the game and select **Quit Game** in the Pause Menu, or open Pause Menu, VISE Plugins, Native Quit to configure backgrounds and options live.

## Features

### Save and quit

Selecting **Quit Game** opens the game's full-screen exit prompt with three choices: **Save and quit**, **Quit without saving**, and **Cancel**.

- **Verified autosave.** Confirming **Save and quit** triggers an autosave in the background and keeps the alert screen open until VISE confirms the save write finished. If the game blocks saving during a mission, NativeQuit stays open and explains how to exit without saving.
- **Second confirmation for unsaved exits.** Choosing **Quit without saving** dims the full-screen alert behind a bottom **YES** or **NO** confirmation bar. Choosing **NO** returns to the exit prompt cleanly.
- **Classic or instant modes.** Disable **Save Before Quit** for the classic two-button **YES** or **NO** prompt, or enable **Skip Confirmation** to exit immediately from the Pause Menu.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/pause-menu-entry.png" alt="Quit Game entry inside the in-game Pause Menu" width="100%"><br>
      <sub><b>Pause Menu entry.</b> Adds Quit Game directly to the Pause Menu, or inside VISE Plugins on older VISE builds.</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/confirm-modal.jpg" alt="Full-screen Exit Game screen with Save and Quit, Quit Without Saving, and Cancel buttons" width="100%"><br>
      <sub><b>Full-screen Save and Quit.</b> Saves before closing, quits without saving, or cancels using the game's alert screen.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="assets/quit-without-saving-confirm.jpg" alt="Dimmed exit alert with bottom Quit Without Saving confirmation bar" width="100%"><br>
  <sub><b>Unsaved exit confirmation.</b> Choosing Quit without saving dims the alert behind a second confirmation bar with live controller or keyboard prompts.</sub>
</p>

> [!IMPORTANT]
> Save and Quit waits for VISE to confirm the autosave write before closing the game. On unsupported VISE builds without save-write tracking, Save and Quit refuses to exit instead of risking unsaved progress.

---

### Exit backgrounds and live preview

NativeQuit includes 20 named exit backgrounds translated across all 13 supported languages: 6 classic backdrops and 14 extra game silhouettes.

- **No-repeat random rotation.** Enabled by default. Shuffles through every background turned on in the **Backgrounds** tab and finishes the active pool before repeating.
- **Custom randomizer pool.** Toggle any of the 20 backgrounds on or off in the **Backgrounds** tab, or set `alert_background_pool` in `NativeQuit.ini`. At least one background stays enabled.
- **Live hover preview.** Hovering any background in the **Quit & Alert** or **Backgrounds** tab renders a right-column preview card with matching pink, blue, or purple backdrop colors. Thumbnails decode on demand from your local game files, and this repository ships no game textures.
- **Matched native themes.** Extra silhouettes pair with their native purple or blue alert backdrop theme automatically. If the optional alert hook for extra silhouettes is unavailable on a given build, NativeQuit falls back to the 6 classic backdrops through VISE's GameUI API.

---

### Input and clean shutdown

Gamepad, keyboard, and mouse inputs work at the same time. Prompt icons adapt automatically to Xbox, PlayStation, Nintendo Switch, and keyboard or mouse.

<div align="center">

| Action | Xbox | PlayStation | Nintendo Switch | Keyboard and mouse |
| :--- | :---: | :---: | :---: | :---: |
| Save and quit / Confirm | A | Cross | B | Enter, Space, or click |
| Quit without saving | X | Square | Y | Left or Right, then Enter |
| Cancel / Back | B | Circle | A | Esc, Backspace, or click outside |

</div>

- **Clean process exit.** Sends the game window the same close command as Alt+F4. If the game fails to finish unloading after a few seconds, NativeQuit terminates the process so it does not stay running in the background.
- **Overlay and fallback safety.** Works with Frame Generation overlays, and switches to a drawn confirmation panel if full-screen alerts are unavailable or disabled. When a host does not draw overlays at all, selecting **Quit Game** follows **Save Before Quit** directly.

---

### Languages and update alerts

- **13 languages.** Follows the in-game language automatically within about 10 seconds across English, French, German, Italian, Spanish, Portuguese, Polish, Russian, Korean, Japanese, Simplified Chinese, Traditional Chinese, and Turkish, or pins a specific language in settings.
- **Crisp CJK rendering.** Draws Chinese, Japanese, and Korean labels via cached Windows system font canvases (`Microsoft YaHei UI`, `Microsoft JhengHei UI`, `Yu Gothic UI`, and `Malgun Gothic`) on ABI 1.10 or newer hosts.
- **Optional startup checks.** Shows brief startup notices when a newer NativeQuit release is published or when your installed VISE version is below the recommended release. Both alerts can be turned off in settings.

## In-game settings

All options live in 3 Pause Menu tabs under Pause Menu, VISE Plugins, Native Quit on VISE `v1.2.2+`. Changes take effect immediately and save to `NativeQuit.ini`.

| Tab | Options |
| :--- | :--- |
| Quit & Alert | Save Before Quit, Skip Confirmation, Native Full-Screen Alert, Randomize Alert Background, Alert Background (20 named choices) |
| Backgrounds | On or off toggles for all 20 named backgrounds (Classic 1 to 6 and Extra 7 to 20) with a live hover preview card |
| Options | Language (Auto or 13 languages), Check for Updates, Outdated VISE Warning |

> [!NOTE]
> Manual edits to `NativeQuit.ini` also hot-reload while the game runs. Every key is listed in [NativeQuit.ini.example](NativeQuit.ini.example). Diagnostic logs write to `NativeQuit.log` next to the plugin.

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
