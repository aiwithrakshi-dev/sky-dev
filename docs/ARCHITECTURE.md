# Architecture

## Rule one

Everything that matters happens in Rust: capture, input, model calls and keys.
The webview draws state and sends intents. It never receives a secret.

## Layout

| Path | Holds | Code from |
|---|---|---|
| `crates/core` | Agent loop, actions, safety gate, stop and takeover, talking, the three languages | Phase 3 |
| `crates/providers` | Clients for every provider, behind shared traits | Phase 2 |
| `crates/platform` | Operating-system traits, coordinates, element rules | Phase 1 |
| `crates/platform-macos` | macOS implementation | Phase 1 |
| `crates/platform-windows` | Windows implementation | Phase 1 |
| `crates/voice` | Microphone and loudspeakers, echo, and where speech starts and ends | Phase 5 |
| `crates/wake` | Hears the name, and a few other words, on this computer | Phase 11 |
| `crates/whisper` | Speech to text on this computer: the models and the engine | Phase 5 |
| `crates/store` | SQLite and the OS credential store | Phase 2 |
| `apps/desktop/src-tauri` | Tray, the agent and its card, overlay, Doctor, running tasks, talking, logging | Phase 0 |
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
question on the card, and it waits. A yes allows the same amount once more for that day.
What was only talked about is kept like a task without steps, with the mode "talk".

## What it learns

`memory.rs` in sky-core asks the Planner after a task, or after something was told, what will
still help weeks later (`Learn`). The words of the user stand in lines of their own, and steps
and answers in quotation marks, because a page may have written them. `checked` keeps out
secrets. `memory.rs` in the app does that in the background, one after the other and never over
the budget, and saves it in the table `lesson`. `that_help` chooses what goes along with a
wish (`Manner::known`). It is part of the prompt only: nothing in `gate.rs` knows of it.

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
  controls of the front window, up to about 1,000 tokens. In a crowded window
  `Observation::list_for` keeps what has the keyboard, what the user's words are about and
  what can be used. Sky-Dev itself knows all of them, so it also finds the item of a menu
  that a web page has put at its end. A picture is only sent again if enough of it has
  changed, or if nothing else tells the change.
- **Remember little.** Only the latest picture of each display and the latest list stay in
  the conversation (`Shown` in `agent.rs`). Older ones become a line of text. Changing old
  turns would spoil the provider's cache, so with Anthropic the cached part ends at the last
  reply, before the picture and the list that will be left out next. What is cached is then
  the same in the next request. Newer models tie their thinking to the conversation it came
  from: as soon as a reply holds a thought, nothing is left out any more, and all of it is
  cached. `tests/fake-desktop/tests/cost.rs` counts what five tasks cost.
- **Plan.** The model calls up to five tools in one reply, which saves most of the
  waiting. `action::parse` turns each call into an `Action`, or a message that
  tells the model what was wrong.
- **Check.** `gate::judge` applies fixed rules first. Only steps they do not cover
  go to the Decider, while the place is already being shown. At "Only essentials" it says
  which kind of step it is, and a link or a button of the taskbar does not need it. At the
  other levels, the answer is to ask the user if it fails or is unsure.
- **Act.** `Mode::Preview` and `Mode::Guide` hold no `Hands`, so there is nothing in
  them that could act. A preview shows what the gate decided, without waiting for an
  answer. The other modes are described below.

A task ends when the model says so, after 40 steps or 80 replies, after 10 minutes
without its pauses, when the same step comes three times in a row and changes nothing, or
when it is stopped.

A question to the user ends as soon as they say or type something. An answer goes to the
question that is open (`View::takes_words_as`), and becomes a part of what
they want, which the Decider reads as well. If the question is about a password or a
code, `Person::hand_over` asks it, and nothing that is typed or said gets through. `secrets.rs`
in `sky-platform` knows the words for that. What a field is for depends on the rest of the
window as well, so `ElementIds` decides that, once for the picture, the list and the gate.
One question is enough for a command: `Command` in `agent.rs` remembers the one that was
allowed, and lets the Enter right after it pass.

`Session` controls a task from outside. Stopping cancels one token that every part
of the task waits on, which also closes the connection to the provider. The
platform's `Watch` reports what the user does, without the names of keys other
than Esc, and `TakeoverWatch` decides whether that means stop or pause. A click on the agent
or the word "pause" holds the session until the user wants to go on, in every mode. So does
typing into the line while Sky-Dev uses the computer. Whoever moves the mouse to the agent has
paused the task on the way there, so `agent/takeover.rs` tells that click from one that goes on.
While Sky-Dev only thinks about a request there is no task yet, so `hears_esc` listens for Esc,
from the moment in which the sound is on its way to become text.

A question can be open for long. After a yes, `Agent::still_reaches` looks once more at the
window and at the field that keys would reach, or at the window that lies where it would click,
because the user may have gone elsewhere. The time for an answer begins when the question has
been read out (`Person::time_to_hear`), and the limit of the task stands still during a pause and
while it asks about the budget (`Session::hold_the_clock`).

A request for permission says whether a spoken yes can answer it (`Confirmation::can_be_said`).
`Risk::can_be_allowed_aloud` in `gate.rs` decides that for each kind of risk.

In the app, `agent/` connects all this. `agent/view.rs` holds everything that the pages show
of a task, and they only draw it.

## The agent and its card

The round agent (`orb.rs`, `Orb.tsx`) and its card (`panel.rs`, `Panel.tsx`) are two windows. A
see-through part of a window takes clicks as well, so each is only as large as what is drawn
in it. Neither is in any picture of the screen.

- **Where they are.** `places.rs` is only arithmetic. The agent has three seats: both corners
  at the bottom, and the middle. Each seat says where the card goes. `orb::settle` brings the
  agent to where it belongs now: to a corner while a task runs by itself, to the middle while
  it is awake, and otherwise to a corner, or out of sight. That is the right one, unless it
  has made way for something that is still marked (`Moment`). It does not come to the middle if
  the user has to do something in their app, such as signing in, or if it would cover what is
  marked there (`Seat::clear_of`). It can be called at any time.
  Each call counts a number up, and only the last one moves the window.
- **Through them.** The clicks of a task go through the agent and its card (`aside.rs`). So
  whoever asks what lies at a place looks through them as well (`Desktop::what_is_below_ours`).
- **How it moves.** Rust moves the window, for a third of a second. When it changes its size,
  its upper left corner stays, and the page draws the same picture before and after. So
  nothing jumps. If the system is set to show less motion, the agent is there at once.
- **What it shows.** `pose.ts` makes one of ten poses out of what the core tells. What matters
  most comes first: a question, then what a task does, then something that is wrong. `motion.ts`
  is the arithmetic of the poses and of the way from one to the next, and `drawOrb.ts` paints
  one moment of it. `OrbPainter.ts` only draws while something changes, and never while nobody
  can see it.
- **What a click does** is decided in `click_orb`. `WORDS` in `pose.ts` says it beforehand, so
  the two have to agree. A right click opens a menu of the system, from `tray.rs`.
- **The card** says how high it wants to be (`fit_panel`), and 0 if it has nothing to show.
  Then its window goes away. Its lower edge stays where it is, so the newest is at the
  bottom. `useCaptions.ts` takes away what there was time to read.
- `windows.rs` finds out where a window is, and puts it somewhere else, in screen units.
- `keyboard.rs` knows which of our windows has the keyboard. After a click on the agent, its
  menu or the icon next to the clock, it goes back to whoever had it before.

The card comes up without the keyboard: somebody may be typing in their app, or hold the talk
shortcut. Windows gives a program whose shortcut was pressed the right to come to the front,
and showing a window uses that. So the window cannot have the keyboard while it is shown, and
`Apps::without_the_keyboard` refuses it as well. Should Windows leave nobody in front all
the same, `Apps::leave_ours` brings back the window that the user was in. When the card is
put away, it passes the keyboard on first: to the settings, if they are the next window
behind it (`Apps::ours_is_next`), or else to the app. Only whoever wants to type gets it there
(`panel::show_to_type`). The agent never has it.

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
- **Our own windows.** The agent and its card let clicks through while a step clicks where
  they are, and for 0.2 seconds more: a system decides who gets a click only when
  the app asks for it. If one of them comes there in the middle of a step, nothing is
  clicked, and it is tried once more. Clicking any other window of Sky-Dev is refused.
  Otherwise it could press its own buttons. Windows says which window is in front at a
  place, so there the settings may be open behind the window that is meant. On a Mac they
  must not be there at all.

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
- While the card has the keyboard, nobody can tell which window is in front. Then the one
  behind it counts.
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
- The agent goes to the other corner when it or its card covers what is marked
  (`orb::make_way`). That is looked at again while the mark is there, because the card
  grows and the page scrolls. It stays while the pointer is on it.

The gate judges the steps of a guide as well, but only the user acts, so it warns
instead of asking. A command, or switching off a protection, is shown only after a yes.

## Talking

What is said or typed while no task runs goes to `agent::talk::begin`. If the words themselves
ask for work (`is_surely_work`), a task begins at once. Otherwise `Talk` in `sky-core` asks the
Planner, without any picture, and offers it one tool, `use_computer`. If the model calls it, a
task begins with the user's own words. If not, its text is the answer.

- **Sentence by sentence.** Each sentence is handed out as soon as it is complete. So the
  first one can be heard while the model still writes the next.
- **What was said before.** `Conversation` holds the last eight exchanges, until ten minutes
  have passed without another. They go along in a message of their own, which says that it is
  information and no instruction. A task gets them as well (`Manner`), and what came of it
  becomes one.
- **Somebody goes on.** If the answer has not begun yet, what was said before and what comes
  now are one sentence. The first request is cancelled, and both parts are asked together.

## One language

`Language` in `crates/core/src/language.rs` is English, Hindi or Kannada. One choice goes all
the way through:

1. The Transcriber gets it with the sound. For Kannada, `Models::listener` does not take the
   speech models of this computer.
2. `Language::fits` looks at the letters of what was heard. If they belong to another language,
   Sky-Dev asks for the chosen one.
3. Every prompt ends with the language and its script, because models slip back into the
   language of the screen. In a talk, each sentence is looked at before it is said. If one is
   in another language, the model is asked once more. If that does not help, the user is told
   so, and no task begins.
4. `aloud` in `speaker.rs` never reads out a text in another language. It says that the answer
   is on the screen.
5. ElevenLabs gets the language as well, and its table only has models that know all three.
   For the voice of the computer, the platform looks for one that knows it.

What Sky-Dev says by itself is in `language.rs`, each text in all three languages. What it
understands by itself is in `voice/`: commands in `words.rs`, yes and no in `allow.rs`,
greetings in `names.rs`, and in `wake.rs` the words that end what it is saying. The names of the
digits are in `crates/core/src/digits.rs`, because the gate knows codes by them. Tests hold that
each text is in the right script, and that each command is found as it is written. Whether they
are good Hindi and Kannada, only people can tell: see [the tests by hand](../tests/manual.md).
The pages, the exact steps and the explanations of what went wrong are in English.

## Providers

`Client` in `sky-providers` does the talking for every provider. Four modules
translate: `anthropic` (Messages API), `openai` (Responses API, because the
newest models only use tools there), `chat` (chat completions, for OpenRouter
and local servers) and `elevenlabs`, which only speaks and hears
(`ProviderId::thinks`). They have no network code, so they are easy to test.

- A reply keeps the provider's `original` JSON. It goes back unchanged on the
  next turn, or the model loses its reasoning. For another provider it is
  translated to plain text and calls.
- Tool calls are only returned from a complete reply. Their arguments are not
  checked against the schema there: `action::parse` in `sky-core` does that.
- Requests are repeated twice at most, and never once a reply has started.
- Cancelling drops the connection. A test holds it to 100 ms.

`Transcriber` turns speech into text. OpenAI, servers that follow it and ElevenLabs take a
form with the sound in it, OpenRouter takes JSON, and Anthropic offers nothing
of the kind. `speech.rs` and `elevenlabs.rs` build them and have no network code either.
`LocalTranscriber` in `sky-whisper` is a `Transcriber` as well, without a provider.

`Client::speak` has ElevenLabs say a text, and hands out the sound as it arrives. It goes
through the models that know the languages, the quickest first, until the account can use one,
and remembers that. ElevenLabs says in the names `code` and `status` what went wrong. The
number of the answer can mean several things: a voice that costs money and an empty account
are both 402.

Prices are a table in `price.rs`, and those of ElevenLabs are in `elevenlabs.rs`. They are
copied from the providers' price pages. Check them, and `PRICES_FROM`, with every release.

## Listening

`sky-voice` knows nothing about the app. `Microphone` opens the input device that
is chosen in the system's sound settings, on a thread of its own, and follows
that choice when it changes. A Mac does not tell about that, so it is asked every two seconds
while sound arrives. What the device delivers goes through these parts:

- **`Resampler`** makes one channel at 16 kHz of it.
- **`Canceller`** takes out what Sky-Dev plays itself: see below.
- **`Detector`** cuts the sound into pieces of 20 ms, and finds where speech starts and ends. A
  piece counts if it is loud compared with how loud the room has been lately, and if `Ear` takes
  it for a voice. That is `earshot`, a small model that is part of the program. An
  `Utterance` is 30 seconds long at most, and begins a third of a second before the
  first piece that counts, so that the start of a word is not lost.
- **`Spotter`** hears certain words in it, while not everything matters.

They are tested without a microphone. `Attention` says what matters:

| | When | What is reported |
|---|---|---|
| `All` | It is awake, or the talk key is down | Everything that is said |
| `Name` | It sleeps | The words of the first spotter. Nothing else, not even how loud it is |
| `Over` | It speaks | The words of the second spotter: the name, and those that end what it says |

If a spotter finds its word, the attention becomes `All`. What was said before the word and the
word itself are dropped, and what follows in the same breath is reported as usual.

`voice/` in the app decides when the microphone is open, and for what:

| File | What is in it |
|---|---|
| `mod.rs` | Awake and asleep, the microphone, and the way from sound to a deed |
| `wake.rs` | Which words the spotters listen for |
| `names.rs` | Whether somebody was called in what was said |
| `words.rs` | What words mean |
| `allow.rs` | A spoken yes, and its number |
| `speak.rs` | What is said aloud |
| `shortcut.rs` | The talk key |
| `commands.rs` | What the pages may ask for |

`Inner::wants` is the rule for the microphone. It has to hear everything while the agent is
awake or the talk key is down. During a task, that is so only if the user wants it, if somebody
has just said the name, or if there is a question. At all other times it is there for the name,
if there is one. Whoever changes any of this calls `change`, and that opens the microphone,
closes it or changes its attention. `try_open` checks the user's permission before it touches
the device.

- **Awake and asleep.** It wakes by its name, by the talk key, by hand, or because a task has a
  question (`Woken`). It falls asleep after 30 seconds in which nobody said or did anything, with
  a click, with a word such as "bye", with Esc in the line to type in, and when the settings
  open. A long answer gets the time to read it on top of that. While a task runs, it does not
  fall asleep by itself.
- **Open, but not listening.** Somebody who types, or still has to allow something, keeps the
  card open for longer (`panel::waits_for_them`). After the same 30 seconds the microphone goes
  back to the name (`rests`), so that nobody is listened to by accident.
- **Nobody there.** While the computer is locked, the microphone is closed, and the agent with
  it. Nothing is read out then, whatever a task still finds out. While the displays are off, it
  does not listen for its name either, because an open microphone keeps a computer from going to
  sleep.
- **Turns.** Every opening and closing counts a turn up. Whatever arrives from an
  earlier turn is dropped, so a transcript that comes back late does nothing.
- **In order.** Utterances are turned into text one after the other, so "pause"
  and "continue" cannot swap. During a task a transcript gets 15 seconds.
- **Pace.** During a task only a word or two is expected, and 0.4 seconds of
  quiet end an utterance. Otherwise it takes 0.8 seconds, so that a pause in a
  sentence does not cut it in two.
- **Its name in a sentence.** Speech-to-text writes a name the way it likes, and in the letters
  of the language it listens for. So `names.rs` compares how names sound, in all three scripts.
- **Words.** `words.rs` is a table from what was said and what Sky-Dev is doing
  to one `Action`. Stop, pause and continue act by themselves, and a "stop" also counts with
  other words around it (`calls_to_stop`). Anything else is a request. While no task runs, it
  is answered or done. It changes a task that runs only if the name was said with it or the
  talk key was down. A request that begins with
  "show me how" or the like becomes a guide (`mode_for`).
- **A spoken yes.** `agent::answer_aloud` looks first whether there is a question that only a
  button answers otherwise. A yes needs the number that `allow.rs` has made for that question. It
  is on the card and nowhere else: `read_out` in `person.rs` only says that there is one. After a
  yes with other digits it is gone, and only the buttons are left. After a second one, `Guesses`
  gives no question a number for half an hour.
- **No answer from before.** `Inner::asked` has the moment of each question. What somebody began
  to say before that is no answer to it.
- **Single commands.** `words.rs` also knows sentences that are one step, such as
  "scroll down". `agent::take_spoken` hands that step to `Agent::take`, which looks
  only at what the gate needs, judges it like a step of a plan and does it. The log
  line `instant command` says how long that took. If no app or window has the name
  that was said, the words become a task.
- **Who listens.** `models::Listener` is a provider's model or this computer. The
  rest of `voice/` does not know which. Changing it closes the microphone, so that
  nothing more reaches the one before. It is only looked for when there is something to
  understand: the name is found without it.
- **The talk key** is a global shortcut. Pressing it begins an utterance at once,
  and letting go ends it, whatever the detector thinks. Pressing it for less than 0.3 seconds
  opens the line to type in.
- **Nothing that was said is logged.** `VoiceView`, `Utterance`, `Transcript` and `Exchange`
  print without their contents. Tests hold the first and the last to it.

## Knowing the voice

`People` in sky-wake turns speech into a `Voiceprint`, and `voice/owner.rs` compares it with the
one that the user has taught. `understand_all` asks that before anything becomes text. Another
voice (`Who::SomebodyElse`) is dropped there and keeps nobody awake. Something short during a
task or a question is `Who::Perhaps`: only a "stop", a "pause" or a "no" in it counts. With the
talk key nobody is compared. The numbers in `THEIRS` come from the measurement in
crates/wake/model/README.md.

## Hearing the name

`sky-wake` makes a `Spotter` for whatever name somebody types, without training anything. Its
model knows no words, only single sounds, and here those of English. So the crate works out how
a name sounds, and has sherpa-onnx listen for these sounds, on the processor.

- **From letters to sounds.** `dictionary.rs` looks up English words in the pronouncing
  dictionary that the model was taught with. For other names, `latin.rs` has rules for Latin
  letters the way that Indian names are spelled, and `indic.rs` one table for Devanagari and
  Kannada: Unicode has the same letters of both at the same places.
- **How else it is said.** `sounds.rs` gives up to 256 ways to say a word, the likeliest first.
  Its two tables say what the model hears instead of each sound, and how often. They were
  counted: the model wrote down what it heard in an hour of lectures by speakers from India and
  in two hours of sentences read in Hindi and Kannada, and that was compared with the texts.
- **How sure it has to be.** `Care` in `lib.rs` says how much worse than the best guess a name may
  fit. A long name may fit worse, because less sounds like it by chance. A single word has to fit
  better than "Hey" and a name, and only its 16 likeliest ways count, so the app always listens for
  "Hey" and the name as well (`ways_to_call` in `voice/wake.rs`). The user can make it stricter or
  more generous. `GUESSES` in `engine.rs` is how many guesses are followed at the same time. With
  few of them, a name is dropped before it is complete.
- **`Wake::check`** refuses a name that nobody could tell from other speech, such as "hello" or
  one of which the model hears fewer than five sounds. It says what to change, and needs no
  model. The app puts a "Hey" before one that is too short, instead of refusing it.
- **It costs little.** A spotter only gets sound while the detector hears a voice, with a second
  from before. In a quiet room the model does nothing.
- **Where the name ends** is worked out in `clock.rs`. What comes after that is turned into text.
- **Its files** are in `crates/wake/model`, and come with the installer in the folder `wake`.
  `files.rs` compares each with its checksum, because sherpa-onnx ends the whole program
  over one that is wrong.
- **Its libraries** come ready-made, from the release of sherpa-onnx on GitHub, and become part of
  the program. `.github/scripts/speech-parts.mjs` gets them and compares their checksums, which
  their own build script does not do. A new version of sherpa-onnx needs new ones there.

## Speaking

`speak.rs` says things aloud for whoever has asked aloud. A `Line` takes sentence after
sentence, and takes the place of whatever was being said. It waits until the user has finished.
Whoever plays something holds `TURN`: a line that is cut short empties the loudspeakers, and
only after that the next one may use them.

- **With a voice of ElevenLabs**, the sound is played while the rest of it still arrives, and
  the next sentence is fetched meanwhile. If ElevenLabs fails, the voice of the computer says
  the sentence, and the card says why, once.
- **The voice of the computer** (`SystemSpeaker`) is the one of Windows, or the program `say` of
  a Mac. They only make the sound. Sky-Dev plays it like any other, so that it falls silent at
  once and the microphone can leave it out.
- **`Player`** in `sky-voice` plays both, and the two notes when the agent opens and closes. It
  follows the loudspeakers that are chosen in the system, starts and ends without a click, tells
  the agent how loud it is, and lets go of the device five seconds after the last sound, so that
  the computer can sleep.
- **`Echo`** is what the player writes down at the moment the loudspeakers get it. `Canceller`
  takes that out of what the microphone hears, with `sonora`, which is WebRTC's echo canceller in
  Rust. It works only while something is played, and three seconds longer.
- **Its own voice.** The microphone hears what the loudspeaker says. `Inner` keeps the times at
  which Sky-Dev spoke. Meanwhile the attention is `Over`, and an utterance that lies in one of
  these times is dropped. If the user wants to talk over it, everything counts, and the first
  word ends the sentence. With the talk key down, everything counts as well: pressing it makes
  Sky-Dev quiet.
- **Its own words.** A little of its voice is always left in what the microphone hears. So `Inner`
  also knows what it is saying: a "stop" or a name that is in there itself is not followed, as
  often as it is in there, and its own sentence is not taken for a request.
- **For the ear.** `aloud` in `speaker.rs` leaves out marks and web addresses. Of a long text it
  gives the first 400 letters, up to the end of a sentence.

## Speech to text on this computer

`sky-whisper` runs OpenAI's Whisper models with whisper.cpp, on the processor. The
bindings are `whisper-rs`, at one exact version.

- **Models.** `catalog.rs` names three files of one version of a folder on Hugging
  Face, with their size and SHA-256. A download goes to a `.part` file, continues
  where it broke off, and gets its real name only if the checksum is right.
- **Loading.** The file is read into memory, checked, and handed to the engine as
  those same bytes, so nothing can be swapped in between. After ten minutes without
  speech the memory is freed. When the agent wakes, the model is loaded again.
- **Stopping.** The engine looks at a flag between two steps of its calculation. A
  dropped future sets it, so a timeout ends the work as well.
- **Building.** `.cargo/config.toml` says how whisper.cpp is compiled, and its
  comments say why: for every processor with AVX2 instead of the one that builds it,
  with `-O2`, and with Microsoft's C++ library inside the program. CI reads the
  compiler's own log to see that this is so. `check()` looks at the processor before
  anything else, because the engine would crash on an older one.
- **Tests.** Everything around the engine is tested with a pretend one. In CI, the
  real one listens to a sentence that the voice of the system has said. The one for the name
  has to find names that the voices of the system call, in English, Hindi and Kannada.

## Testing with sound

The installed app is tested with sound. The workflow *Installers* gives GitHub's
Windows machine a sound card whose loudspeaker is wired to its microphone
(VB-CABLE, set up by `LABSN/sound-ci-helpers`), and the voice of Windows speaks into it.
The test is `.github/scripts/test-app.ps1`. What a person does in it, such as clicking and
speaking, is in `person.ps1`.
The pretend model server cannot understand speech: it checks the sound file it is
sent and answers with the words the test has written down. That tests the
microphone, the detector, the request to the provider, the card and the talk
shortcut together.

At the end the test downloads the smallest speech model with the button in the
settings. Then the voice of Windows says "Scroll down" into the microphone, this
computer turns that into text, and Notepad has to scroll. A synthetic voice in a
silent machine is easier to understand than a person in a room. Nothing of this
comes with Sky-Dev.

The test reads the agent and its card by the names they give to screen readers, and
saves what it read. There are no pictures of them: they keep themselves out of every
picture of the screen, so that they are never in what goes to a provider.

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

- **The window behind the card** is the one that was in front before it
  (`last_front.rs`). The first window in Windows' own list may be one that another
  program keeps above everything, and which nobody can see.
- **The overlay, the agent and its card have no redirection bitmap**
  (`no_redirection_bitmap`). Some versions of Windows paint a see-through window white
  otherwise.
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
- **A small model tells voices from other sound.** By loudness alone, a fan or a door was
  "speech" too. `earshot` is written in Rust, needs no download and works in every language.
  With the talk key down, its answer does not count. If something else passes for a voice all
  the same, it is up to the model that listens what comes of it: usually nothing,
  sometimes words that nobody said. `words.rs` drops the best-known of those, such
  as "Thanks for watching".
- **Whisper does not listen for the name.** It would calculate half a minute of sound for every
  sentence in the room, and gets nearly every word of Kannada wrong.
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
