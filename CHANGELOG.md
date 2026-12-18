# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] - 2026-12-18

### Added

- Added `skip_confirmation = false` option in `NativeQuit.ini` (with live hot-reload) to bypass the confirmation modal and quit immediately when selecting **Quit Game**.

### Fixed

- Added a Win32 `GetAsyncKeyState` keyboard polling fallback (plus Up/Down/W/S support), System32 `xinput1_4.dll` fallback, and `winmm.dll` (`joyGetPosEx`) DirectInput/HID gamepad fallback so keyboard and controllers work reliably across all ports.
- Added shared process-scoped toast slot stacking (`Local\AuroViseToastSlot_*`) so update toasts from multiple plugins stack cleanly instead of overlapping.

## [0.1.0] - 2026-12-18

### Added

- Native Pause Menu **Quit Game** entry (VISE ABI 1.5 `register_pause_entry`) with a full-screen confirmation modal (`Cancel` / `Quit Game`), smooth fade-in and fade-out transitions, and full gamepad (SDL3 + XInput), mouse, and keyboard support across all compatible ports.
- Graceful game exit via `WM_CLOSE` with automatic `ExitProcess(0)` fallback.
- Optional startup update checker (`check_updates = true` in `NativeQuit.ini`) with a left-aligned DX12 overlay toast (`VISE::_SHOW_HINT` fallback).
