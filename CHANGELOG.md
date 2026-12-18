# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
