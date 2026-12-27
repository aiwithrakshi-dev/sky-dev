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
| `crates/voice` | Microphone, and where speech starts and ends | Phase 5 |
| `crates/whisper` | Speech to text on this computer: the models and the engine | Phase 5 |
| `crates/store` | SQLite and the OS credential store | Phase 2 |
| `apps/desktop/src-tauri` | Tray, windows, overlay, Doctor, running tasks, logging | Phase 0 |
| `apps/desktop/src` | React UI | Phase 0 |
| `tests/fake-desktop` | A pretend mail app and scripted models | Phase 3 |
| `tests/real-desktop` | Everyday tasks in real apps, with a scripted model | Phase 4 |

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
from the system, and `Found::into_element` drops it for any secure field. A field
that is called "Verification code" or the like counts as secure, too. For the two names
that mean different things, "Code" and "PIN code", `ElementIds::secrets` looks at the
rest of the window. Where such fields are goes along as `WindowContents::secrets`, and
`look.rs` paints those places black before a picture is made smaller and sent.

- **Menus.** Windows gives an open menu a window of its own, and a Mac keeps menus
  outside of every window. Both are read along with the window in front, so that a
  model can name an item of an open menu.
- **One place.** `read_at` says what a click at a point would reach. Steps that a
  model gives as x and y are named and judged by that and not by the list, which does
  not have everything: a menu may lie over the control in it.
- **What can be seen.** A field with a long letter in it says how high the whole letter
  is, and its middle may be far below the window. `Found::view` is the part that is in
  view. Clicks, marks and the list for the model all go by that. Not every app says
  what scrolls, so for a large control the system is also asked what a click at a few
  places on it would reach (`place_in_sight`).
- **Our own windows.** A Mac answers questions about them on the thread that asks,
  and crashes if that is not the main one. So `who_is_at` finds the owner of a place
  first, and only the app that owns it is asked.

## What may be seen

`Sight` in `crates/platform/src/privacy.rs` is what the user has chosen: hidden apps, and
in private mode the only one that is not. `set_sight` holds for everything from the next
look on, so a change needs no new task. Apps go by the name that the system has for them:
the program file on Windows, the bundle on a Mac. `names.rs` knows what people call them,
and that is what decides whether two of them are one app.

- **`Scene`** in `crates/platform/src/scene.rs` works out what a picture may show in which
  place, from the windows of the display from back to front. Each place shows the screen,
  nothing, or the own picture of one window. `Frame::show_only` paints that.
- **On Windows** a picture has everything in it that is on the display, so `Scene` is asked
  before and after it was taken, and `Stage` remembers which windows have just come, gone
  or moved, because they may still fade. `EnumWindows` leaves out what Windows shows above
  every program, such as messages, the Start menu and the widgets. So `above_programs` goes
  through all windows one by one, which takes less than a millisecond.
- **On a Mac** the system leaves out whole apps itself, also a window that opens right
  before the picture is taken. It would show what is behind them, so `Scene` makes those
  places black.
- **Overlays.** Many programs keep a window over all others that shows little or nothing.
  Where one of them must not be seen, the picture shows the app behind it. Otherwise it
  would have black holes that nobody can explain.
- `WindowContents::withheld` stands for a window that must not be read, and has no name.

## History and budget

`history.rs` in the app begins and ends a task in the store, and keeps its pictures if
the user wants that. Usage is linked to the task by its number. Before each request to the
Planner the loop asks `Person::may_spend`. If the money for today is used up, that is a
question in the bar, and it waits. A yes allows the same amount once more for that day.

## New versions

`update.rs` in the app looks once a day and holds what it finds. `Status` is all that the
pages know about it. The work itself does Tauri's updater, only from Rust: no page may call
it. On Windows the installer closes the app, puts the new one in its place and opens it. On a
Mac the app replaces itself and starts again. `latest.json` in a release names one file for
each kind of computer. `.github/scripts/updates.mjs` writes it and checks every signature in
it the way the app does.

`release.yml` calls `installers.yml`, so what is published is what was tested. There, an
older version with a key of its own is installed and is offered updates by a server on the
same machine. It refuses what was not signed for that version, and becomes the new one. On
Windows it also has to stay there if the system does not start the installer.

A task and an update never run at the same time. Each announces itself first and then looks
for the other, in `agent::begin` and in `update::download_and_install`.

## Running a task

`Agent` in `sky-core` repeats: look, plan, check, act. It knows no operating
system and no vendor. It works through four traits, so tests can replace each
one: `Desktop` (sees and draws), `Hands` (acts), `Person` (asks and tells) and the
providers' `Planner` and `Decider`.

- **Look.** One picture of each display, 1280 pixels long at most, and the
  controls of the front window, up to about 2,000 tokens. Sky-Dev itself knows all of
  them, so it also finds the item of a menu that a web page has put at its end. A
  picture that looks the same as last time is not sent again. The conversation only
  grows at its end, so that providers can reuse what they have already read.
- **Plan.** The model calls up to five tools in one reply, which saves most of the
  waiting. `action::parse` turns each call into an `Action`, or a message that
  tells the model what was wrong.
- **Check.** `gate::judge` applies fixed rules first. Only steps they do not cover
  go to the Decider. If it fails or is unsure, the answer is to ask the user.
- **Act.** `Mode::Preview` and `Mode::Guide` hold no `Hands`, so there is nothing in
  them that could act. A preview shows what the gate decided, without waiting for an
  answer. The other modes are described below.

A task ends when the model says so, after 40 steps or 80 replies, after 10 minutes
without its pauses, when the same step comes three times in a row and changes nothing, or
when it is stopped.

A question to the user ends as soon as they say or type something. An answer in the bar
goes to the question that is open (`View::takes_words_as`), and becomes a part of what
they want, which the Decider reads as well. If the question is about a password or a
code, `Person::hand_over` asks it, and nothing that is typed gets through. `secrets.rs`
in `sky-platform` knows the words for that. What a field is for depends on the rest of the
window as well, so `ElementIds` decides that, once for the picture, the list and the gate.
One question is enough for a command: `Command` in `agent.rs` remembers the one that was
allowed, and lets the Enter right after it pass.

`Session` controls a task from outside. Stopping cancels one token that every part
of the task waits on, which also closes the connection to the provider. The
platform's `Watch` reports what the user does, without the names of keys other
than Esc, and `TakeoverWatch` decides whether that means stop or pause.

In the app, `agent/` connects all this. `agent/view.rs` holds everything the panel
shows, and the page only draws it.
The panel is a pill with Play, Pause and Stop, in a see-through window. The page
tells Rust how much room it needs, and the window grows and shrinks with it. Pressing Pause holds the session
until Play, in every mode. So does typing into the pill while Sky-Dev uses the computer.

The pill comes up without the keyboard while someone holds the talk shortcut. Windows
gives a program whose shortcut was pressed the right to come to the front, and showing a
window uses that. So the window cannot have the keyboard while it is shown, and
`Apps::without_the_keyboard` refuses it as well. Should Windows leave nobody in front all
the same, `Apps::leave_ours` brings back the window that the user was in. When the pill is
put away, it passes the keyboard on first: to the settings, if they are the next window
behind it (`Apps::ours_is_next`), or else to the app.

## Several steps in one reply

Steps from one reply run in order. Before each one after the first, the agent
looks at the screen again, and the gate judges the step by what is there now. A
step that names a spot in a picture is dropped if the picture has changed since
the model saw it. The rest are dropped as soon as one is not done. `done` and
`ask_user` may not follow a step in the same reply, so the model sees the result of
its steps first. They may follow `annotate`, which changes nothing: so a question
about the screen is answered with a single reply.

`Caution` says what this user wants to be asked about. It can make the gate ask
less, but never lets it type a password.

## Acting

`hands.rs` in `sky-core` carries out steps through the `Platform` traits.

- **Pieces.** A step is cut into pieces of a few milliseconds, such as 20 typed
  characters. `Access` runs one at a time, and none after the task was stopped or
  the user took over. Letting go of all keys waits for the piece that is running,
  so nothing can be pressed after it.
- **Checked again.** The gate judges a control as it was in the last look. Asking
  the user can take 30 seconds. So right before acting, the control has to have
  the same name, be enabled and not be a password field. If it moved, the pointer
  follows. Before every piece of typing, the field that has the keyboard is
  checked as well.
- **Nothing in between.** Right before a click, the system is asked what the click would
  reach (`place_in_sight`). If something else lies over all of the control, the step
  fails with `PlatformError::Covered`: nobody has judged what lies there.
- **Taking over.** If the user did anything between the plan and the step, the step
  is dropped and the agent looks again.
- **Our own windows.** The panel lets clicks through while the agent clicks where
  the panel is, and for 0.2 seconds more: a system decides who gets a click only when
  the app asks for it. Clicking any other window of Sky-Dev is refused. Otherwise it
  could press its own buttons. Windows says which window is in front at a place, so
  there the settings may be open behind the window that is meant. On a Mac they must
  not be there at all.

`ControlHands` uses the mouse and keyboard. `BackgroundHands` asks the app itself,
through UI Automation or the macOS accessibility API, and looks at one window
only. While that one cannot be read, `look_at_window` returns nothing instead of the
window in front. Apps differ in what they offer. If a step is not possible, the user is asked
once whether Sky-Dev may use the mouse and keyboard for the rest of the task, and
`HandedOver` continues from there. That is only offered if Control is turned on.

## Guiding

In a guide the model uses the same tools, and they mean something else: `click`
shows the user what to click. `action::tools(true)` describes them that way, and
`Agent::lead` carries them out: find the place, judge it, show it, wait, and tell the
model how it went. `type_text` takes a place, and may leave out a text that only the
user knows. `label` names something that an earlier step of the same reply brings up,
such as an item of a menu, and is only found by exactly those words.

**Noticing.** `Follow` in `follow.rs` decides whether a step was done. It is plain
arithmetic with times, and tested as a table. It gets what the `Watch` reports, which
is where the mouse was pressed and that some key went down, but never which one: only
whether it was Escape, or one of those that go to another app. And it gets the control
itself, several times a second: whether it is ticked now, has the keyboard, has other
contents, has moved or is gone.

- A click counts when it is let go inside the control, and typing when the keyboard
  has been quiet for 2.5 seconds.
- After anything else it waits 8 seconds, or 2.5 if the control is gone. Then the agent
  looks by itself, and asks the model only if something changed. Each time the same
  step comes again, it waits longer.
- While another app is in front, it waits without looking, and nothing that is done
  there counts. The one exception is a step that has led there by itself, such as a
  click on the taskbar or Enter in the Start menu (`led_there`). The same goes for the
  time between two replies (`until_they_are_back`) and after a pause.
- `Here` in `here.rs` knows where a guide goes on: in the window that was looked at last,
  and in one that the step before has brought up. That is a new window within 20 seconds,
  or within 3 seconds one that was open before, as long as the user has begun nothing
  else since. While Windows asks for a permission, that time stands still. The agent watches
  for them while the model plans, too (`keep_track`). When a dialog of another program
  closes, the guide goes back to where it was.
  Everything else is the user's own business until they are back, or press "Go on here".
  The taskbar and the desktop belong to File Explorer, and are not the way back to a folder.
- A picture that was taken in the moment in which they left is thrown away.
- While the bar has the keyboard, nobody can tell which window is in front. Then the one
  behind the bar counts (`Desktop::behind_the_bar`).
- A finger on a touch screen and a tool for dictation send no event. The system's clock
  of the last input (`Input::idle_for`) at least says that somebody is there. A swipe to
  another desktop sends none either, but then the window from before is missing in the list
  of the system. So is one that was closed, so the system is asked which of the two it is
  (`Apps::is_on_another_desktop`). A click in the Dock or on the taskbar may lead anywhere.
- A click that completes a step only stands for the place where it was. A notification may
  lie over the same control, and a click on that one is for another app.
- `tests/fake-desktop/tests/guide.rs` lets a pretend user do forty guides in any order they
  like, and fails if Sky-Dev ever looks at an app that they went to by themselves.
- What was done before the step was shown counts if it was a click, because a user
  can be faster than a model. A field that was filled in meanwhile is not shown at all.
- A control that the page builds anew is found again by its name and place.
- `x` and `y` are only used while the picture is right: if the user did anything since,
  the agent looks once more before it shows the step.

**Drawing.** `agent/drawing.rs` holds what is drawn, in screen units, and works out
what each display shows, in the units of its page. That is the only place where
scaling matters, and it is tested at 100 to 200 percent in both kinds of units. The
scale of a page is more than that of its display: Windows multiplies it by the size of
text that the user has set (`System::page_scale`).
`agent/marks.rs` owns the windows. It sends a whole drawing, and only if it has
changed. The page finds room for the notes (`placing.ts`), because only the page
knows how large a text is.

- The overlay lets every click through, for ever. The button that clears it is a
  small window of its own, which never takes the keyboard.
- Marks follow their controls, and hide while one is scrolled away or something lies
  over it (`Accessibility::place_in_sight`). A spot in a picture has nothing to follow, so
  it goes away as soon as the wheel is turned.
- After each new drawing the overlay is lifted above open menus. Nothing can be lifted
  above the Start menu and the quick settings of Windows (`Apps::front_hides_drawings`).
  Then the words of the step stand beside them.
- What is explained stays beside the step that comes with it, until the next step.
- When a step has been out of sight for a second, its words are shown without a place,
  so that the user still knows what to do.
- After the task, explanations stay until the next click or key in another app, or for
  two minutes. Only for that the input watch goes on, and while an answer is read out,
  so that Esc twice ends it. After a task in Background no click counts: the user was
  clicking in another app all the time.
- The bar goes to the other end of the display when it covers what is marked
  (`bar_place.rs`). That is looked at again while the mark is there, because the bar
  grows and the page scrolls.

The gate judges the steps of a guide as well, but only the user acts, so it warns
instead of asking. A command, or switching off a protection, is shown only after a yes.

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

`Transcriber` turns speech into text. OpenAI and servers that follow it take a
form with a sound file in it, OpenRouter takes JSON, and Anthropic offers nothing
of the kind. `speech.rs` builds both and has no network code either.
`LocalTranscriber` in `sky-whisper` is a `Transcriber` as well, without a provider.
`Speaker` says text aloud. The only one is `SystemSpeaker` in `sky-core`, which uses
the voice of the system through the `Speech` trait of the platform.

Prices are a table in `price.rs`, copied from the providers' price pages. Check
it, and `PRICES_FROM`, with every release.

## Listening

`sky-voice` knows nothing about the app. `Microphone` opens the input device that
is chosen in the system's sound settings, on a thread of its own, and follows
that choice when it changes. Whatever the device delivers becomes one channel at
16 kHz in `Resampler`. `Detector` cuts that into pieces of 20 ms and decides by
loudness alone where speech starts and ends. It compares each piece with how loud
the room has been lately, so it works with a quiet and with a loud microphone. An
`Utterance` is 30 seconds long at most, and begins a third of a second before
the first loud piece, so that the start of a word is not lost. Detector and
resampler are plain arithmetic, and are tested without a microphone.

`voice/` in the app decides when the microphone is open. There are four reasons:
the user asked (the bar opened, or its microphone button), a task runs, the talk
key is down, or what was said with the key down is still on its way. Without a
reason the microphone is closed. `try_open` checks the user's permission and the
chosen model before it touches the device.

- **Turns.** Every opening and closing counts a turn up. Whatever arrives from an
  earlier turn is dropped, so a transcript that comes back late does nothing.
- **In order.** Utterances are turned into text one after the other, so "pause"
  and "continue" cannot swap. During a task a transcript gets 15 seconds.
- **Pace.** During a task only a word or two is expected, and 0.4 seconds of
  quiet end an utterance. Otherwise it takes 0.9 seconds, so that a pause in a
  sentence does not cut it in two.
- **Words.** `words.rs` is a table from what was said and what Sky-Dev is doing
  to one `Action`. Stop, pause and continue act by themselves. Anything else is a
  request. It starts a task when none runs, and changes a running one only if
  the talk key was down. A request that begins with "show me how" or the like becomes
  a guide (`mode_for`).
- **Single commands.** `words.rs` also knows sentences that are one step, such as
  "scroll down". `agent::take_spoken` hands that step to `Agent::take`, which looks
  only at what the gate needs, judges it like a step of a plan and does it. The log
  line `instant command` says how long that took. If no app or window has the name
  that was said, the words become a task.
- **Who listens.** `models::Listener` is a provider's model or this computer. The
  rest of `voice/` does not know which. Changing it closes the microphone, so that
  nothing more reaches the one before.
- **Its own voice.** The microphone hears what the loudspeaker says. `Inner` keeps
  the times at which Sky-Dev spoke, and drops an utterance that lies in one of them.
  With the talk key down that does not count: pressing it makes Sky-Dev quiet.
- **The talk key** is a global shortcut. Pressing it begins an utterance at once,
  and letting go ends it, whatever the detector thinks. A request made that way
  may be a single word.
- **Nothing that was said is logged.** `VoiceView` and `Utterance` print without
  their contents, and a test holds the first to it.

## Speech to text on this computer

`sky-whisper` runs OpenAI's Whisper models with whisper.cpp, on the processor. The
bindings are `whisper-rs`, at one exact version.

- **Models.** `catalog.rs` names three files of one version of a folder on Hugging
  Face, with their size and SHA-256. A download goes to a `.part` file, continues
  where it broke off, and gets its real name only if the checksum is right.
- **Loading.** The file is read into memory, checked, and handed to the engine as
  those same bytes, so nothing can be swapped in between. After ten minutes without
  speech the memory is freed. Opening the microphone loads the model again.
- **Stopping.** The engine looks at a flag between two steps of its calculation. A
  dropped future sets it, so a timeout ends the work as well.
- **Building.** `.cargo/config.toml` says how whisper.cpp is compiled, and its
  comments say why: for every processor with AVX2 instead of the one that builds it,
  with `-O2`, and with Microsoft's C++ library inside the program. CI reads the
  compiler's own log to see that this is so. `check()` looks at the processor before
  anything else, because the engine would crash on an older one.
- **Tests.** Everything around the engine is tested with a pretend one. In CI, the
  real one listens to a sentence that the voice of the system has said.

## Testing with sound

The installed app is tested with sound. The workflow *Installers* gives GitHub's
Windows machine a sound card whose loudspeaker is wired to its microphone
(VB-CABLE, set up by `LABSN/sound-ci-helpers`), and plays made-up sound into it.
The pretend model server cannot understand speech: it checks the sound file it is
sent and answers with the words the test has written down. That tests the
microphone, the detector, the request to the provider, the bar and the talk
shortcut together.

At the end the test downloads the smallest speech model with the button in the
settings. Then the voice of Windows says "Scroll down" into the microphone, this
computer turns that into text, and Notepad has to scroll. A synthetic voice in a
silent machine is easier to understand than a person in a room. Nothing of this
comes with Sky-Dev.

The test reads the bar by the names it gives to screen readers, and saves what it
read as `windows-bar.txt`. There are no pictures of the bar: it keeps itself out
of every picture of the screen, so that it is never in what goes to a provider.

## Testing guides

`tests/fake-desktop/tests/guide.rs` runs whole guides with a scripted model and a
pretend user, who clicks and types in a pretend mail app. The clock jumps to whatever
comes next, so ten minutes of silence take no time.

`tests/real-desktop` asks real systems what no pretend one can show: whether an open
menu is read, and whether a control is found again after the user was in another app.

In the workflow *Installers*, the installed app guides a pretend user through Notepad
on Windows. The test clicks and types like a person, reads what is drawn by the names
that screen readers get, and counts how often the model was asked.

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

- **The window behind the bar** is the one that was in front before it
  (`last_front.rs`). The first window in Windows' own list may be one that another
  program keeps above everything, and which nobody can see.
- **The overlay and the bar have no redirection bitmap** (`no_redirection_bitmap`).
  Some versions of Windows paint a see-through window white otherwise.
- **Windows over the screen are closed, not hidden.** Showing one again would give it
  the keyboard.
- **TypeScript 6, not 7.** `typescript-eslint` does not support 7 yet.
- **ESLint 10 with an override.** `eslint-plugin-jsx-a11y` only declares support
  up to 9. Its rules were checked on 10 and work.
- **macOS 13.0 to 13.2.** Tailwind CSS 4 needs Safari 16.4, which shipped with
  macOS 13.3. Older installs that never updated Safari may draw the UI wrongly.
- **Capture takes one picture at a time.** The agent needs one before each step,
  which costs less than a stream that runs all the time. On macOS each picture
  starts a stream, because the single-picture API needs macOS 14.
- **Keyboard shortcuts on macOS follow the layout.** `layout.rs` asks macOS which
  key types a letter. Those functions only work on the main thread.
- **The talk shortcut does not, on a Mac.** The shortcut library takes a key by
  what the layout prints on it on Windows, and by where it is on a Mac. The
  settings read a press the same way (`KEYS_BY_LABEL`), so the keys that are
  shown are the keys that work. On a Mac they are named as on a US keyboard.
- **Speech is found by loudness, not by a model.** It costs nothing, needs no
  download and works in every language, but a door that slams is "speech" too.
  What comes of such a sound is up to the model that listens: usually nothing,
  sometimes words that nobody said. `words.rs` drops the best-known of those, such
  as "Thanks for watching".
- **The program contains Microsoft's C library.** Rust usually leaves it to Windows.
  The speech engine needs the C++ library, which Windows does not come with, and the
  two have to match. So both are built in (`crt-static`).
- **Whisper always calculates half a minute.** A short sentence takes as long as a
  long one. That is how the models were trained.
- **Raw input is switched off on Windows.** The window library asks for it, and then
  Windows hides the keyboard from our own Esc listener.
- **`macOSPrivateApi` is on.** Transparent windows need it. It rules out the Mac
  App Store.
- **CI builds for the runner's own processor.** The universal macOS build comes
  with the release workflow in Phase 8.
