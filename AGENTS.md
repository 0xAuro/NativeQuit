# Agent & Contributor Guide

This repository builds `NativeQuit.asi`, an injected Windows DLL plugin for VISE. Keep the codebase strict, deterministic, and safe inside a live game process.

## Architecture

- **Pure logic vs. thin FFI/HUD glue:** Keep state machines, INI parsing, version comparison, layout math, localization, and glyph/ring math in pure Rust functions with unit tests. Keep `src/lib.rs`, `src/vise.rs`, `src/log.rs`, and `src/button_icons.rs` as thin Win32/VISE glue.
- **Zero-panic runtime:** Never call `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, or `dbg!()` in non-test code (enforced by `[lints.clippy]` in `Cargo.toml`). Handle errors explicitly or fall back cleanly so the plugin never crashes the host process.
- **Hot-path safety:** Avoid blocking I/O, network calls, or heavy heap allocations on per-frame draw/tick callbacks. Background work (such as update checks or save waits) belongs off the render callback.

## Unsafe & Lint Discipline

- Every `unsafe` block must be as narrow as possible and carry a `// SAFETY:` comment explaining the upheld invariant (`undocumented_unsafe_blocks = "warn"`, `unsafe_op_in_unsafe_fn = "deny"`).
- `allow_attributes_without_reason = "deny"` is enforced. Do not silence warnings with bare `#[allow(...)]`. Fix the root cause first; if an exception is genuinely unavoidable, use `#[expect(lint_name, reason = "...")]` (or `#[allow(lint_name, reason = "...")]`) with a concrete justification.
- Keep functions small and readable (`cognitive-complexity-threshold = 20`, `too-many-lines-threshold = 100` in `clippy.toml`). Extract cohesive helpers instead of growing monoliths.

## Required Preflight Before Every Commit

Run the single local preflight script and ensure it exits 0:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/check.ps1
```

Pass `-Fix` to auto-format with `rustfmt` before re-checking.

## Hygiene & Commit Rules

- Never include game-title or trademark strings, host/runner names or links, or local user filesystem paths (PII) anywhere in tracked files, commit messages, or PR descriptions.
- Never add AI co-author trailers (`Co-Authored-By:` referencing AI tools/providers).
- Use Conventional Commit / PR titles (`feat:`, `fix:`, `chore:`, `docs:`, `refactor:`, `test:`, `style:`).
