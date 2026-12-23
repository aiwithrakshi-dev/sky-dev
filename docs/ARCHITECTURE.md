# Architecture

## Rule one

Everything that matters happens in Rust: capture, input, model calls and keys.
The webview draws state and sends intents. It never receives a secret.

## Layout

| Path | Holds | Code from |
|---|---|---|
| `crates/core` | Agent loop, action schema, safety gate, session state | Phase 3 |
| `crates/providers` | One module per provider, behind shared traits | Phase 2 |
| `crates/platform` | Operating-system traits | Phase 1 |
| `crates/platform-macos` | macOS implementation | Phase 1 |
| `crates/platform-windows` | Windows implementation | Phase 1 |
| `crates/voice` | Microphone, voice detection, speech-to-text | Phase 5 |
| `crates/store` | SQLite and the OS credential store | Phase 2 |
| `apps/desktop/src-tauri` | Tray, windows, commands, logging | Phase 0 |
| `apps/desktop/src` | React UI | Phase 0 |
| `tests/` | Fake-desktop harness and recorded fixtures | Phase 3 |

The library crates contain only a description until their phase. The app does
not depend on them yet.

## Adding a command

A webview can only call a command that appears in all three places:

1. the handler list in `src-tauri/src/lib.rs`
2. the command list in `src-tauri/build.rs`
3. a permission in `src-tauri/capabilities/`, for that window

## Logs

JSON, one file a day, seven days kept, in the system's log folder for the app.
Every line passes through a redactor before it is written.

## Choices worth knowing

- **TypeScript 6, not 7.** `typescript-eslint` does not support 7 yet.
- **ESLint 10 with an override.** `eslint-plugin-jsx-a11y` only declares support
  up to 9. Its rules were checked on 10 and work.
- **macOS 13.0 to 13.2.** Tailwind CSS 4 needs Safari 16.4, which shipped with
  macOS 13.3. Older installs that never updated Safari may draw the UI wrongly.
- **CI builds for the runner's own processor.** The universal macOS build comes
  with the release workflow in Phase 8.
