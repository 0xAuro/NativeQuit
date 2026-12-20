# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.1] - 2026-12-20

### Added

- Remote `vise-compat.json` version check with separate `min_vise_version` (required, orange-red alert) and `recommended_vise_version` (recommended, amber alert) pins fetched on startup, falling back to compiled-in `0.9.1` constants when offline.

## [0.2.0] - 2026-12-20

### Added

- Startup VISE version check (`MIN_VISE_VERSION = 0.9.1`) that warns when the installed VISE bundle is outdated, deduplicated across `0xAuro` plugins so only one warning is shown per game session, with `warn_outdated_vise = true` in `NativeQuit.ini` to opt out.
- Live 30-second countdown (`(hiding alert in Ns)`) on startup alerts, with the VISE warning stacked cleanly above mod update cards.

### Changed

- Unified startup alert toast style, purple accent, typography, and dynamic sizing with `NativeFirstPerson`.
- Prefers the native VISE Pause Menu Quit icon (`VISE_PAUSE_ICON_STOCK` index `6`) when supported by the host, falling back to the stock Game icon (`1`) on older VISE releases, and uses VISE ABI 1.10 GPU gradient (`draw_rect_gradient`) when available.

### Fixed

- Ignored mouse clicks when the game window is not in the foreground (prevents Alt-Tab clicks from interacting with the confirmation modal).
- Stopped retrying/logging `register_pause_entry` every tick on hosts where registration fails, and avoided per-tick session mutex locking once registered.
- Added a 160 ms open-debounce to VISE `on_key` callbacks (matching keyboard/gamepad pollers), increased `WM_CLOSE` teardown grace period to 500 ms before `ExitProcess(0)`, and cleared VISE toast slot state on plugin shutdown.

## [0.1.2] - 2026-12-18

### Changed

- Redesigned the quit confirmation prompt as a clean bottom panel (`EXIT GAME?`) that matches the game's style, with a fading pink divider line and simple **YES** / **NO** choices (defaulting to **NO**).

### Fixed

- D-Pad Left/Right now switches between **YES** and **NO** immediately with no delay and matches the left-to-right layout.
- Pressing Back (`B` or `Esc`) to cancel now reliably returns you to the Pause Menu instead of closing the whole Pause Menu.
- If you unpause while the prompt is fading out, it now closes cleanly right away.

## [0.1.1] - 2026-12-18

### Added

- Added a `skip_confirmation` setting in `NativeQuit.ini` (defaults to `false`) if you want **Quit Game** to exit immediately without showing the confirmation screen. Changes apply live without restarting the game.

### Fixed

- Improved controller and keyboard compatibility across all ports (supports arrow keys, WASD, PlayStation/DualSense, Xbox, and generic controllers).
- Update alert popups now stack neatly instead of overlapping if multiple mods show an update notice at the same time.

## [0.1.0] - 2026-12-18

### Added

- Native Pause Menu **Quit Game** entry (VISE ABI 1.5 `register_pause_entry`) with a full-screen confirmation modal (`Cancel` / `Quit Game`), smooth fade-in and fade-out transitions, and full gamepad (SDL3 + XInput), mouse, and keyboard support across all compatible ports.
- Graceful game exit via `WM_CLOSE` with automatic `ExitProcess(0)` fallback.
- Optional startup update checker (`check_updates = true` in `NativeQuit.ini`) with a left-aligned DX12 overlay toast (`VISE::_SHOW_HINT` fallback).
