# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.8.1](https://github.com/0xAuro/NativeQuit/compare/v0.8.0...v0.8.1) (2027-01-02)


### Bug Fixes

* compatibility patch for newer runners with separated game folders and VISE v1.3.0 (restores live exit-background previews in Settings and updates Save and Quit VISE requirements) ([efadcdc](https://github.com/0xAuro/NativeQuit/commit/efadcdc97c3cebbc6b4349be9a5ade2f92b76a24))

## [0.8.0](https://github.com/0xAuro/NativeQuit/compare/v0.7.1...v0.8.0) (2027-01-02)


### Features

* Add a Backgrounds tab in VISE Plugins -&gt; Native Quit and matching INI setting so you can choose which backgrounds appear in random rotation ([ab9c330](https://github.com/0xAuro/NativeQuit/commit/ab9c3300716cf3ecae257d844b4f3a9b720b7741))
* Match extra exit silhouettes to their native purple or blue alert backdrop theme ([ab9c330](https://github.com/0xAuro/NativeQuit/commit/ab9c3300716cf3ecae257d844b4f3a9b720b7741))
* Replace generic Picture 1-20 labels with descriptive names for every exit background in all 13 supported languages ([ab9c330](https://github.com/0xAuro/NativeQuit/commit/ab9c3300716cf3ecae257d844b4f3a9b720b7741))
* Show a live preview card with matching backdrop colors when hovering over any background in Native Quit settings ([ab9c330](https://github.com/0xAuro/NativeQuit/commit/ab9c3300716cf3ecae257d844b4f3a9b720b7741))

## [0.7.1](https://github.com/0xAuro/NativeQuit/compare/v0.7.0...v0.7.1) (2026-12-31)


### Bug Fixes

* keep the same randomized exit background visible when switching to the Saving screen after choosing Save and Quit ([e80ff86](https://github.com/0xAuro/NativeQuit/commit/e80ff8673027db3c27f5d5448db06c3bfd2850cf))

## [0.7.0](https://github.com/0xAuro/NativeQuit/compare/v0.6.0...v0.7.0) (2026-12-31)


### Features

* expand full-screen quit alert backgrounds from 6 to 20 native silhouettes (yacht, sports car, city skyline, beach umbrellas, seaplane, martini, pistol, palms, and more) in both random and static modes ([ad1d400](https://github.com/0xAuro/NativeQuit/commit/ad1d400a2a13d76e92e38cccb711061b980f860c))
* **lang:** localize the in-game Native Quit settings page across all 13 languages and refresh it when the language changes ([88d6da1](https://github.com/0xAuro/NativeQuit/commit/88d6da174bd8e88328a667c46d7f317e8aab23a3))


### Bug Fixes

* **lang:** improve CJK punctuation, Simplified Chinese wording, early menu language detection, and overlapping CJK toast rendering ([88d6da1](https://github.com/0xAuro/NativeQuit/commit/88d6da174bd8e88328a667c46d7f317e8aab23a3))

## [0.6.0](https://github.com/0xAuro/NativeQuit/compare/v0.5.1...v0.6.0) (2026-12-29)


### Features

* add a Native Quit settings page under VISE Plugins in the Pause Menu (pending an upcoming VISE update to appear; for now, configure options in NativeQuit.ini, which now hot-reloads automatically) ([1fb8498](https://github.com/0xAuro/NativeQuit/commit/1fb84987a6752436311eea9c7ef26d721ead3d1f))
* randomize the full-screen quit alert background across all six pictures by default without repeating the last one (set alert_background_random = false in NativeQuit.ini to pin a static background) ([efecc97](https://github.com/0xAuro/NativeQuit/commit/efecc97ab2207875e3a851bcd46e303f5ef6f1e4))
* the buttons on the exit screen and its confirmation now look like the game's own ([78c2c10](https://github.com/0xAuro/NativeQuit/commit/78c2c1032c8fc4fec5b43c007ca3e0609a090c2e))


### Bug Fixes

* add full Traditional Chinese (zh-tw) translation and Microsoft JhengHei UI font support so Pause Menu, quit confirmation, and alerts render cleanly instead of garbled Simplified characters ([6595abc](https://github.com/0xAuro/NativeQuit/commit/6595abceaca276e452e67a95ecb7d5d540778778))
* disallow alert_background = 0 in NativeQuit.ini so the full-screen exit alert never shows a blank white background (out-of-range values fall back to 2) ([1b6a019](https://github.com/0xAuro/NativeQuit/commit/1b6a019316319d0f7a36e0c4d261d57885e8ca5a))
* point the Save and Quit feature alert to VISE Plugins -&gt; Native Quit when the in-game settings page is available, falling back to NativeQuit.ini instructions on older VISE versions ([fb9cdad](https://github.com/0xAuro/NativeQuit/commit/fb9cdade14d4681d7b31b6646c36b264a39ef6b6))

## [0.5.1](https://github.com/0xAuro/NativeQuit/compare/v0.5.0...v0.5.1) (2026-12-28)


### Bug Fixes

* make the native quit screen work reliably with Frame Generation Safe Mode and multi-threaded renderers on updated VISE builds ([e63e414](https://github.com/0xAuro/NativeQuit/commit/e63e4149793355fb784d68eaa8f32693a2f79a20))

## [0.5.0](https://github.com/0xAuro/NativeQuit/compare/v0.4.5...v0.5.0) (2026-12-27)


### Features

* Quit Game now asks on a full-screen page in the game's own style, which stays up while your progress is saved ([a8b3702](https://github.com/0xAuro/NativeQuit/commit/a8b3702bc180ba1fd0cfeccdda559cc921089b37))
* Quit Without Saving now asks for confirmation before closing the game, and No takes you back to the exit screen ([a8b3702](https://github.com/0xAuro/NativeQuit/commit/a8b3702bc180ba1fd0cfeccdda559cc921089b37))


### Bug Fixes

* improve Bluetooth PlayStation controller support (including controllers connected mid-session) and overall menu stability ([0058195](https://github.com/0xAuro/NativeQuit/commit/00581952a7de0547fb89b8ef9614a1f78819f313))
* improve plugin hot-reloading, controller detection, and volume restoration after an interrupted exit ([08d6734](https://github.com/0xAuro/NativeQuit/commit/08d6734dba2eab1912bd0dc886741a156d12dd96))
* prevent a brief audio blip while closing the game and improve controller responsiveness in the quit menu ([876b54b](https://github.com/0xAuro/NativeQuit/commit/876b54b42ef251b174bcd65abd1a86d9a272c8ac))
* speed up Save & Quit, fail fast when saving is blocked during a mission, and fix Frame Generation overlay lag for Chinese, Japanese, and Korean text ([08d6734](https://github.com/0xAuro/NativeQuit/commit/08d6734dba2eab1912bd0dc886741a156d12dd96))

## [0.4.5](https://github.com/0xAuro/NativeQuit/compare/v0.4.4...v0.4.5) (2026-12-25)


### Bug Fixes

* **modal:** eliminate open hiccup and ignore overlay windows on clean exit ([#92](https://github.com/0xAuro/NativeQuit/issues/92)) ([1fd6a20](https://github.com/0xAuro/NativeQuit/commit/1fd6a20ca91c7345d98af281da9aa3426e1e74b8))
* **ui:** match fallback busy ring to native outlined arc ([#85](https://github.com/0xAuro/NativeQuit/issues/85)) ([8502154](https://github.com/0xAuro/NativeQuit/commit/8502154b8646f874b6d42e9ade5393aad14b5920))


### Performance Improvements

* guard idle save locks, backoff empty winmm slots, and disable thread DLL calls ([#91](https://github.com/0xAuro/NativeQuit/issues/91)) ([9ec2a16](https://github.com/0xAuro/NativeQuit/commit/9ec2a1623ad50e2f9951a73daabbf0bf5799263a))

## [0.4.4](https://github.com/0xAuro/NativeQuit/compare/v0.4.3...v0.4.4) (2026-12-24)


### Bug Fixes

* **ui:** restore proper loading animation on save and quit ([#81](https://github.com/0xAuro/NativeQuit/issues/81)) ([ec38bed](https://github.com/0xAuro/NativeQuit/commit/ec38bed90d28980d595036c875d78c88fd1618f7))

## [0.4.3](https://github.com/0xAuro/NativeQuit/compare/v0.4.2...v0.4.3) (2026-12-24)


### Bug Fixes

* **audio:** close multi-endpoint, late-session, and hot-reload edge cases ([#75](https://github.com/0xAuro/NativeQuit/issues/75)) ([c20d1c2](https://github.com/0xAuro/NativeQuit/commit/c20d1c28d6fa6c5524273a02b151d294c6776c55))
* **audio:** harden WASAPI volume restore across exit races, all endpoints, and slow boots ([#74](https://github.com/0xAuro/NativeQuit/issues/74)) ([bd834be](https://github.com/0xAuro/NativeQuit/commit/bd834be091e273567aca7eb0000387e089792e53))
* **canvas:** refresh overlay canvases across context/DPI changes and allow Sony HID restart ([#77](https://github.com/0xAuro/NativeQuit/issues/77)) ([27e5c6e](https://github.com/0xAuro/NativeQuit/commit/27e5c6e6e6b4ec15ec88456b0e5d461e26881dc9))
* **config:** atomic INI writes, section-divider sync, and fresh-install alert baseline ([#76](https://github.com/0xAuro/NativeQuit/issues/76)) ([f229316](https://github.com/0xAuro/NativeQuit/commit/f2293160fbefcf1075482d00823460777fbf8360))
* **modal:** guard unfocused/modifier input, release aborted save page, and join workers ([#78](https://github.com/0xAuro/NativeQuit/issues/78)) ([4cacc71](https://github.com/0xAuro/NativeQuit/commit/4cacc71a2f091aa6ca4258d2514738350599f9c4))
* **modal:** reliably detect controllers on open and harden overlay canvas fallback ([#80](https://github.com/0xAuro/NativeQuit/issues/80)) ([fc28553](https://github.com/0xAuro/NativeQuit/commit/fc28553b1ac1dfa7fcce07183bb6e3726147fec4))
* **ui:** signal closing event while saving and exiting ([#69](https://github.com/0xAuro/NativeQuit/issues/69)) ([3288a1b](https://github.com/0xAuro/NativeQuit/commit/3288a1ba9a875e56848eba49781dfbdfd9b08d53))

## [0.4.2](https://github.com/0xAuro/NativeQuit/compare/v0.4.1...v0.4.2) (2026-12-23)


### Bug Fixes

* **save:** close pause menu via VISE pause_close API before saving ([#66](https://github.com/0xAuro/NativeQuit/issues/66)) ([f937a5e](https://github.com/0xAuro/NativeQuit/commit/f937a5ef9dab801b5b25f67626e226aaa600a810))
* **ui:** render CJK overlay text via cached GDI canvases ([#68](https://github.com/0xAuro/NativeQuit/issues/68)) ([449c931](https://github.com/0xAuro/NativeQuit/commit/449c931aa704390fe6353efb7299de3219bf0897))

## [0.4.1](https://github.com/0xAuro/NativeQuit/compare/v0.4.0...v0.4.1) (2026-12-23)


### Bug Fixes

* **pause:** keep Quit Game at the top level of the Pause Menu on newer VISE versions that group plugins into a submenu, with automatic fallback for older VISE ([#58](https://github.com/0xAuro/NativeQuit/issues/58)) ([a1c0f74](https://github.com/0xAuro/NativeQuit/commit/a1c0f741a483568e22cacfe8705320343a1e9e29))
* **input:** eliminate first-open modal lag caused by blocking XInput probes on disconnected controller slots ([#63](https://github.com/0xAuro/NativeQuit/issues/63)) ([c687b6b](https://github.com/0xAuro/NativeQuit/commit/c687b6bc22ea89bcf8364fe49509b414d407859d))
* **quit:** allow saving and quitting cleanly when no host overlay is present ([#62](https://github.com/0xAuro/NativeQuit/issues/62)) ([a7173b3](https://github.com/0xAuro/NativeQuit/commit/a7173b38fc97d59c7e046b79803b66e11ce8e9a5))

## [0.4.0](https://github.com/0xAuro/NativeQuit/compare/v0.3.1...v0.4.0) (2026-12-22)


### Features

* smoother Save & Quit screen with a native-style loading spinner, fade-to-black when quitting without saving, and a clear on-screen notice if auto-save isn't available (keeping the game open so you can choose Quit Without Saving) ([#48](https://github.com/0xAuro/NativeQuit/issues/48)) ([8470647](https://github.com/0xAuro/NativeQuit/commit/8470647ee64b2d7843f1bbad26863f4e57ed15a9))

## [0.3.1](https://github.com/0xAuro/NativeQuit/compare/v0.3.0...v0.3.1) (2026-12-22)


### Bug Fixes

* **audio:** wait for startup WASAPI session and recover stuck-zero mixer volume ([#45](https://github.com/0xAuro/NativeQuit/issues/45)) ([8c3cc93](https://github.com/0xAuro/NativeQuit/commit/8c3cc932f4c40436df7472d73630dc3a1ed312eb))

## [0.3.0](https://github.com/0xAuro/NativeQuit/compare/v0.2.4...v0.3.0) (2026-12-21)


### Features

* add fresh-install silent baseline and max unseen feature alert cap ([#39](https://github.com/0xAuro/NativeQuit/issues/39)) ([1f77e6f](https://github.com/0xAuro/NativeQuit/commit/1f77e6f79f78a270fb0f9da0f26f857c61b56c69))
* append missing template keys to outdated NativeQuit.ini ([#35](https://github.com/0xAuro/NativeQuit/issues/35)) ([110c259](https://github.com/0xAuro/NativeQuit/commit/110c25931f1ecdb9775e90d2d879daf3ea097f5b))
* save before quitting by default ([#33](https://github.com/0xAuro/NativeQuit/issues/33)) ([3ba2c61](https://github.com/0xAuro/NativeQuit/commit/3ba2c610eac117e62b0b1c385cef07d8addc0bb0))


### Bug Fixes

* cap cross-mod toasts at 4 slots and defer overflow ([#37](https://github.com/0xAuro/NativeQuit/issues/37)) ([d642fa1](https://github.com/0xAuro/NativeQuit/commit/d642fa1427e69beb9ddde70ea9d2743feba792f7))
* insert missing INI keys in template order and trim extra blank lines ([#38](https://github.com/0xAuro/NativeQuit/issues/38)) ([0cd3538](https://github.com/0xAuro/NativeQuit/commit/0cd3538d96db37cfca206105ffc6e546f35d395c))

## [0.2.4](https://github.com/0xAuro/NativeQuit/compare/v0.2.3...v0.2.4) (2026-12-21)


### Bug Fixes

* detect hidden and borderless game windows on quit ([#23](https://github.com/0xAuro/NativeQuit/issues/23)) ([7cee6d1](https://github.com/0xAuro/NativeQuit/commit/7cee6d1150747a9c5d089493dd1f4d669722cd6f))

## [0.2.3] - 2026-12-20

### Added
- Embedded [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0, adapted via `@thyaguster` MIT) rendered via VISE ABI 1.10 canvases (`create_canvas`/`update_canvas`/`draw_canvas`), auto-adapting to Xbox, PlayStation, Nintendo Switch, and Keyboard/Mouse.
- Localized full-screen dim overlay with pulsing centered `EXITING...` text across all 12 supported languages when confirming quit (and with `skip_confirmation = true`) so closing feels immediate and clear.

### Changed
- Updated the Quit Game confirmation bottom sheet to match native proportions (`48px` title, `24px` body, `23px` bold `YES`/`NO` prompts, `36px` dynamic button icons) with direct accept/cancel (`A`/`Cross`/`B`/`Enter` quits, `B`/`Circle`/`A`/`Esc` cancels).
- Moved listing images from `docs/portwatch/` into `assets/` and removed `.portwatch`.

### Fixed
- The confirmation panel now answers DualSense, DualSense Edge and DualShock 4 controllers on hosts that load SDL3 but keep PlayStation pads out of it (reading them from HID directly). They are read straight from HID, over USB or Bluetooth, opened shared and only while the panel is open: `winmm` lists them but, over Bluetooth, stops following them once the host switches the pad to its full input report. Before, only the keyboard and mouse worked there.
- The `winmm` fallback for other controllers is used whenever neither SDL3 nor XInput lists a connected controller, not only when SDL3 is missing.

## [0.2.2] - 2026-12-20

### Added

- Localized UI in all twelve languages the game ships (English, French, German, Italian, Spanish, Portuguese, Polish, Russian, Korean, Japanese, Chinese, Turkish): Pause Menu entry, confirmation panel, startup alert cards, and their countdown line.
- Automatic language detection through `LOCALIZATION::GET_CURRENT_LANGUAGE`, re-read every 10 s so a language change is followed as soon as the game itself reports one — including the Pause Menu entry, which is replaced with a freshly labelled one when the language changes (the game draws that label and keeps it for as long as the entry exists); `language = auto` in `NativeQuit.ini` (or a pinned `en, fr, de, it, es, pt, pl, ru, ko, ja, zh, tr`) overrides it, hot-reloaded while playing.

### Changed

- Pause Menu registration now waits for the first language read (up to ~2.5 s) so the entry label is registered in the right language; the game renders that label, and the entry cannot be re-labelled after registration.
- Language detection runs in a VISE script fiber (`register_script`, ABI 1.4) paced by `script_wait`, because the host documents native invocation as valid only on the active script thread; the plugin tick path stays as a fallback for hosts without the "fibers" capability.
- Alert hint bodies are clamped to VISE's documented 255-byte limit on a character boundary, with tests asserting every translated body stays inside the budget.

### Fixed

- Quitting left the game running without a window: `WM_CLOSE` is now posted to the game's own window instead of every visible window of the process, and when the title does not finish unloading within 4 s after its window is gone, the process is ended with `TerminateProcess`. The previous `ExitProcess(0)` fallback could block in the process-detach handlers of the loaded overlays and leak the process with its textures and buffers still resident.
- Kept **Quit Game** registered at the bottom of the Pause Menu (below other plugins like Native First Person) by respecting `REGISTER_DELAY_TICKS` on the language fiber path as well.
- A language problem is now reported once in `NativeQuit.log` (status code, return count, or the unrecognised language id) instead of silently falling back to English.
- `joaat` now matches the RAGE hash the game actually returns from `LOCALIZATION::GET_CURRENT_LANGUAGE` (a shift-based hash, not the FNV-style one), so a language reported as a code hash resolves; anchored by the `joaat("ru") == 0xCF079985` value captured from a Russian client.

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
