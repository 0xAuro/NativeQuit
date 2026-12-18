<div align="center">

# NativeQuit

Standalone [VISE](https://github.com/letilav0/VISE) plugin that adds a **Quit Game** option with a native-style confirmation modal directly to the in-game Pause Menu across any compatible port.

[![Total Downloads](https://img.shields.io/github/downloads/0xAuro/NativeQuit/total?style=for-the-badge&label=Total%20Downloads&color=65a30d)](https://github.com/0xAuro/NativeQuit/releases)
[![Latest Release Downloads](https://img.shields.io/github/downloads/0xAuro/NativeQuit/v0.1.0/NativeQuit-v0.1.0.zip?style=for-the-badge&label=Downloads@Latest&color=dc2626)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.1.0)
[![Release Date](https://img.shields.io/github/release-date/0xAuro/NativeQuit?style=for-the-badge&label=Release%20Date&color=16a34a)](https://github.com/0xAuro/NativeQuit/releases)
[![Latest Release](https://img.shields.io/github/v/release/0xAuro/NativeQuit?style=for-the-badge&label=Release&color=ea580c)](https://github.com/0xAuro/NativeQuit/releases)

[![Mod Size](https://img.shields.io/badge/Mod_Size-0_KiB-0891b2?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.1.0)
[![Repo Size](https://img.shields.io/github/repo-size/0xAuro/NativeQuit?style=for-the-badge&label=Repo%20Size&color=0284c7)](https://github.com/0xAuro/NativeQuit)
[![Issues](https://img.shields.io/github/issues/0xAuro/NativeQuit?style=for-the-badge&label=Issues&color=16a34a)](https://github.com/0xAuro/NativeQuit/issues)

[![License](https://img.shields.io/badge/License-GPL--3.0-ea580c?style=for-the-badge)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.100.1-f97316?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![VISE](https://img.shields.io/badge/VISE-Plugin-7c3aed?style=for-the-badge)](https://github.com/letilav0/VISE)

</div>

## Features

- **Native Pause Menu entry** - Adds a **Quit Game** row directly inside the in-game Pause Menu using VISE ABI 1.5 (`register_pause_entry`).
- **Native-style confirmation modal** - Smooth ease-out fade-in / fade-out modal (`Cancel` / `Quit Game`, defaulting to `Cancel` to prevent accidental exits).
- **Full input support** - Works with gamepad (SDL3 + XInput: D-Pad / left stick, `A` confirm, `B` cancel), mouse (hover, click, outside-click cancel), and keyboard (`Left/Right`, `Enter`, `Esc`).
- **Strictly pause-menu-only** - Never opens during live gameplay or in-game phone menus.
- **Multi-port compatible** - Uses zero memory hooks or game RVAs, so it works across any VISE-enabled port (Vodka, LARP, VIctory, etc.).
- **Clean exit** - Sends `WM_CLOSE` to the game window for graceful shutdown with an automatic `ExitProcess(0)` fallback.
- **Optional update alerts** - Checks GitHub Releases on startup (`check_updates = true` in `NativeQuit.ini`) and displays a brief left-aligned DX12 toast when a newer release is available.

## Install

1. Download **`NativeQuit-v0.1.0.zip`** from [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extract `NativeQuit.asi` and `NativeQuit.ini` into your host's **`plugins/`** folder (alongside your other VISE modules).
3. Open the in-game **Pause Menu** and select **Quit Game**.

## Requirements

- Windows 10 or 11 x64
- [VISE](https://github.com/letilav0/VISE) (ABI 1.5+) with a working `plugins/` folder
- Any VISE-compatible port

## Build from source

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Rename `target\release\NativeQuit.dll` -> `NativeQuit.asi`, copy `NativeQuit.ini.example` -> `NativeQuit.ini`, and place both in `plugins/`.

## License

GPL-3.0-or-later. This mod ships no game files.
