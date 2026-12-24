# Architecture

## Rule one

Everything that matters happens in Rust: capture, input, model calls and keys.
The webview draws state and sends intents. It never receives a secret.

## Layout

| Path | Holds | Code from |
|---|---|---|
| `crates/core` | Agent loop, actions, safety gate, stop and takeover | Phase 3 |
| `crates/providers` | Clients for every provider, behind shared traits | Phase 2 |
| `crates/platform` | Operating-system traits, coordinates, element rules | Phase 1 |
| `crates/platform-macos` | macOS implementation | Phase 1 |
| `crates/platform-windows` | Windows implementation | Phase 1 |
| `crates/voice` | Microphone, voice detection, speech-to-text | Phase 5 |
| `crates/store` | SQLite and the OS credential store | Phase 2 |
| `apps/desktop/src-tauri` | Tray, windows, overlay, Doctor, running tasks, logging | Phase 0 |
| `apps/desktop/src` | React UI | Phase 0 |
| `tests/fake-desktop` | A pretend mail app and scripted models | Phase 3 |

`voice` contains only a description until its phase.

## Adding a command

A webview can only call a command that appears in all three places:

1. the handler list in `src-tauri/src/lib.rs`
2. the command list in `src-tauri/build.rs`
3. a permission in `src-tauri/capabilities/`, for that window

## Screen units

`sky-platform` uses the coordinates each system uses for its mouse: physical
pixels on Windows, points on macOS. `FrameMap` is the only place that converts
between those and the pixels of a picture sent to a model.

## Reading a window

Each control gets a number that stays the same while the control exists and is
never used again. Passwords are kept out twice: the value is never requested
from the system, and `ElementIds::snapshot` drops it for any secure field.

## Running a task

`Agent` in `sky-core` repeats: look, plan, check, act. It knows no operating
system and no vendor. It works through four traits, so tests can replace each
one: `Desktop` (sees and draws), `Hands` (acts), `Person` (asks and tells) and the
providers' `Planner` and `Decider`.

- **Look.** One picture of each display, 1280 pixels long at most, and the
  controls of the front window. A picture that looks the same as last time is
  not sent again. The conversation only grows at its end, so that providers can
  reuse what they have already read.
- **Plan.** The model calls one tool. `action::parse` turns the call into an
  `Action` or a message that tells the model what was wrong.
- **Check.** `gate::judge` applies fixed rules first. Only steps they do not cover
  go to the Decider. If it fails or is unsure, the answer is to ask the user.
- **Act.** `Mode::Preview` holds no `Hands`, so there is nothing in it that could
  act. The panel shows what the gate decided, without waiting for an answer.

A task ends when the model says so, after 40 steps, after 10 minutes, when the
same step comes three times in a row, or when it is stopped.

`Session` controls a task from outside. Stopping cancels one token that every part
of the task waits on, which also closes the connection to the provider. The
platform's `Watch` reports what the user does, without the names of keys other
than Esc, and `TakeoverWatch` decides whether that means stop or pause.

In the app, `agent/` connects all this. `agent/view.rs` holds everything the panel
shows, and the page only draws it.

## Providers

`Client` in `sky-providers` does the talking for every provider. Three modules
translate: `anthropic` (Messages API), `openai` (Responses API, because the
newest models only use tools there) and `chat` (chat completions, for OpenRouter
and local servers). They have no network code, so they are easy to test.

- A reply keeps the provider's `original` JSON. It goes back unchanged on the
  next turn, or the model loses its reasoning. For another provider it is
  translated to plain text and calls.
- Tool calls are only returned from a complete reply. Their arguments are not
  checked against the schema there: `action::parse` in `sky-core` does that.
- Requests are repeated twice at most, and never once a reply has started.
- Cancelling drops the connection. A test holds it to 100 ms.

`Transcriber` and `Speaker` from the plan arrive with voice in Phase 5.

Prices are a table in `price.rs`, copied from the providers' price pages. Check
it, and `PRICES_FROM`, with every release.

## Doctor

Each check runs in Rust and returns a report in plain words. The same checks run
without a user, which is how CI tests real capture and input on Windows:

```sh
sky-dev --self-test report.json
```

The exit code is 0 only if everything passed. The last check waits for someone to
press Esc twice. The file `report.json.waiting` appears when it is time.

## Logs

JSON, one file a day, seven days kept, in the system's log folder for the app.
Every line passes through a redactor before it is written.

## Choices worth knowing

- **TypeScript 6, not 7.** `typescript-eslint` does not support 7 yet.
- **ESLint 10 with an override.** `eslint-plugin-jsx-a11y` only declares support
  up to 9. Its rules were checked on 10 and work.
- **macOS 13.0 to 13.2.** Tailwind CSS 4 needs Safari 16.4, which shipped with
  macOS 13.3. Older installs that never updated Safari may draw the UI wrongly.
- **Capture takes one picture at a time.** The agent needs one before each step,
  which costs less than a stream that runs all the time. On macOS each picture
  starts a stream, because the single-picture API needs macOS 14.
- **Keyboard shortcuts on macOS assume a US layout.** Typing text works with any
  layout. Phase 4 has to fix shortcuts before Control mode ships.
- **`macOSPrivateApi` is on.** Transparent windows need it. It rules out the Mac
  App Store.
- **CI builds for the runner's own processor.** The universal macOS build comes
  with the release workflow in Phase 8.
