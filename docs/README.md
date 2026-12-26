# Sky-Dev

A desktop voice-and-screen agent for macOS and Windows, by MyDesignNexus. You
say or type what you want. Sky-Dev looks at the screen, plans with a model you
choose and pay for directly, and clicks and types for you.

**Status: Phase 8.** Give Sky-Dev a task, typed or spoken, and it looks at your
screen, plans each step with your own model, and works in one of four modes:

| Mode | What it does |
|---|---|
| Control | Uses the mouse and keyboard |
| Guide | Shows you how, one step at a time. You click and type yourself |
| Background | Works in one window. Your mouse and keyboard stay yours |
| Preview | Shows each step on the screen. Touches nothing |

## Get it

Download it from the [releases](https://github.com/aiwithrakshi-dev/sky-dev/releases):

| Your computer | The file that ends in |
|---|---|
| Windows 10 (22H2) or 11 | `_x64-setup.exe` |
| Windows 11 on an ARM processor, such as Snapdragon | `_arm64-setup.exe`. It cannot turn speech into text by itself, so that needs a provider |
| Mac with macOS 13 or newer | `_universal.dmg`. Open it and drag Sky-Dev into Applications |

**New versions.** Once a day Sky-Dev asks GitHub whether there is a newer one. If so, the
bar and the settings offer it, and one click installs it. Your settings, keys and history
stay. Sky-Dev never updates by itself, and you can turn the daily look off under General.

**Removing it.** On Windows, remove it under Settings, Apps. If you tick "Delete the
application data", your settings, history, speech models and keys are deleted as well. On a
Mac, first run this in the Terminal to delete the keys, then put Sky-Dev into the bin:

```sh
/Applications/Sky-Dev.app/Contents/MacOS/sky-dev --forget-keys
```

Its data is in the folders `com.aiwithrakshi.Sky-Dev` under `~/Library/Application Support`,
`~/Library/WebKit`, `~/Library/Caches` and `~/Library/Logs`.

## Using it

Sky-Dev opens as one small pill. The first time, it asks once whether it may use
the computer. After that you type a task and press Play, or you say it. Pause
holds it, and Stop or Esc twice ends it. It also waits as soon as you use the mouse or
type into the bar. It asks before dangerous steps, such as paying, deleting or sending,
and when it is not sure what a step does.

## Being shown how

Choose **Guide** in the options, or just begin with "show me how", "how do I" or
"what does this button do". Then Sky-Dev guides you for that one request, also when
the bar is set to Control or Background.

**If you ask about something**, Sky-Dev frames or circles it on the screen, writes a
few words beside it, and gives the answer in the bar. The drawings go away with your
next click or key in an app, or after two minutes. After a task in Background no click
takes them away, because you were busy with something else: they stay for the two minutes,
or until you press **Clear marks**.

**If you ask how something is done**, it shows you one step after the other:

1. It frames the place, and says what to do in the language you asked in. Below that
   it always writes the exact step itself, such as: Click the button "Insert".
2. You do it. Sky-Dev notices, and shows the next step. You can also press
   **I did it**, or say "next".
3. If you do something else, it waits a few seconds, looks again and goes on from
   there. If you switch to another app, it waits until you come back, without looking.
   **Go on here** tells it to go on where you are now.

| In the bar | What it does |
|---|---|
| **I did it** | Goes on, if Sky-Dev did not notice |
| **Go on here** | In the same place, while you are in another app: goes on there |
| **Pause** and **Play** | While it is paused, Sky-Dev draws, notices and looks at nothing. It is quiet, and does not listen |
| **Show again** | Draws the step anew and reads it out |
| **I need help** | Has the step explained in another way |
| **Do it for me** | Starts the same request in Control, with everything you have said about it since |
| **Clear marks** | Takes the drawings off the screen. The guide goes on |

Click the bar to see all of them: while you work in your app, it is only one line.
You can ask a question at any time, typed or with the talk shortcut. A quick press of
the talk shortcut puts the keyboard into the bar.

In a guide, Sky-Dev never clicks or types. It ends after 40 steps, after an hour, or
after ten minutes without any sign of you.

"Clear marks" is also a small button at the bottom of the screen after an answer, a
line in the tray menu, and something you can say.

Sky-Dev does not notice everything. Scrolling with two fingers on a touchpad, for
example, is not told to other programs in every app. **I did it** always works.

## Making it yours

All of this is in the settings.

| Page | What you can set |
|---|---|
| **General** | Start at login. The pace: one step at a time, normal, or as quick as the apps allow. After how many steps or minutes a task ends. **Your instructions**: what you always want, such as "Write in British English". Your AI provider gets them with every task |
| **Privacy** | **Private mode**: Sky-Dev sees one app, and everything else is black. Or a list of **apps that are never seen**. How sharp the pictures are: sharper ones cost more |
| **Usage** | A **budget** for the day. When it is used up, a task waits and asks whether it goes on |
| **History** | What you asked, the steps, how it ended and what it cost, only on this computer. One button deletes all of it |

A guide has limits of its own: 40 steps and an hour. Requests whose price is not known,
such as those to your own server, do not count for the budget.

## Talking to it

Something has to turn what you say into text. You choose it in the settings, under
Models:

| | This computer | A provider |
|---|---|---|
| How | Download a speech model there, once. The smallest is 78 MB | Choose a Transcriber model |
| Where the sound goes | Nowhere | To the provider |
| What it costs | Nothing | What the provider charges |
| What it needs | A processor with AVX2. Most PCs since 2013 have it, but many with a Celeron or Pentium do not. Every Mac that runs macOS 13 will do | A key, and internet |

Both know many languages. On this computer, the larger models make fewer mistakes
and take longer. **Test** says how long.

Sky-Dev then listens at these times, and at no other:

| When | What it listens for |
|---|---|
| The bar opens, or you press its microphone button | One request. After 20 seconds without speech it stops listening |
| It works on a task | "stop", "pause" and "continue". In a guide also "next", "again" and "help" |
| You hold the talk shortcut, in any app | Whatever you say. During a task, that changes the task |

The talk shortcut is Ctrl+Space until you change it in the settings. The first
two rows can be turned off there.

A spoken "stop" is slower than Esc twice: Sky-Dev waits 0.4 seconds for the end of
the word, and then for the text. It also cannot tell your voice from another one.
[PRIVACY](PRIVACY.md) and [SECURITY](SECURITY.md) say what follows from that.

### Commands that happen at once

These need no plan from a model, so Sky-Dev does them as soon as it has the words.
They are in English, and have to be said by themselves:

| Say | What happens |
|---|---|
| "Scroll down", up, left or right. Also "a bit" or "a lot" | The wheel turns where the pointer is |
| "Scroll to the top", "to the bottom", "page up", "page down" | The page moves |
| "Copy", "paste", "cut", "undo", "redo", "select all", "save", "find" | The usual shortcut |
| "New tab", "close tab", "next tab", "previous tab" | The same |
| "Refresh", "go back", "go forward", "zoom in", "zoom out" | The same |
| "Close window" | It closes. Sky-Dev asks first if you chose to be asked before every risky step |
| "Click here", "double-click", "right-click" | A click where the pointer is. Only while you hold the talk shortcut |
| "Type see you at five" | Those words, where the keyboard is |
| "Again" | The command before it, once more |
| "Press Control C", "press Enter" | Those keys |
| "Open Notepad", "switch to Calculator" | The app opens, or its window comes to the front |

- Everything else is a request, and gets a plan.
- A single word, such as "copy", only counts while you hold the talk shortcut.
  Otherwise people nearby would press your keys.
- They pass the same safety gate as every other step.
- While a task runs they are not taken, because the task has the mouse.
- They use the mouse and keyboard, also when the bar is set to Background. Set to
  Preview or Guide, the bar only shows what would happen.
- They never act on Sky-Dev's own windows.
- "Again" repeats scrolling and changing tabs without the talk shortcut. Everything
  else has to be repeated with it, within 20 seconds.
- "Click" happens where the pointer was when you had said it. If you have moved it
  further since then, nothing is clicked.
- If there is no app or window of that name, the words become a request.

### Answers

If you ask aloud, Sky-Dev answers aloud, with the voice of your system. It reads out
the result of a task, and questions. Whether something is allowed, you always answer
with a button in the bar. Any other question you can answer in the bar's own line, or
with the talk shortcut held down. What you type is answered on the screen only.

To make it quiet, press **Stop speaking** in the bar, press the talk shortcut, or
hide the bar. To keep it quiet, turn answers off in the settings.

While it speaks, it does not listen, or it would hear itself. The talk shortcut
always works.

## Run it

You need:

- Node.js 22 or later
- Rust, through [rustup](https://rustup.rs). The right version installs itself.
- [CMake](https://cmake.org/download/), which builds the speech engine
- Windows: Microsoft C++ Build Tools with "Desktop development with C++", and
  [LLVM](https://github.com/llvm/llvm-project/releases), whose `libclang` reads
  the engine's header files. Without it the build ends with errors about sizes
  in `whisper-rs-sys`
- macOS: `xcode-select --install`

```sh
cd apps/desktop
npm install
npm run tauri dev
```

If the repository is in a synced folder such as OneDrive, point Cargo somewhere
else first. Build output runs to several gigabytes, and syncing locks files.

```powershell
$env:CARGO_TARGET_DIR = "$HOME\.cargo-target\sky-dev"
```

If Windows says "An Application Control policy has blocked this file", Smart App
Control is on. It blocks the unsigned programs that every Rust build creates, so
Sky-Dev cannot be compiled on that PC while it is on.

## Documents

- [FEATURES](FEATURES.md): what Skydive and Freefall do, and what we plan
- [ARCHITECTURE](ARCHITECTURE.md): how the code is laid out
- [SECURITY](SECURITY.md) and [PRIVACY](PRIVACY.md)
- [CONTRIBUTING](CONTRIBUTING.md): checks to run before a commit
- [RELEASING](RELEASING.md): how a new version reaches everybody
- [Changelog](../CHANGELOG.md): what is new in each version
- [Ten everyday tasks](../tests/manual.md): how Control, Background, Guide and voice
  are tested

## Licence

[MIT](../LICENSE). The licences of the open-source parts are in the app, under Settings,
General, Open-source licences. See also
[THIRD_PARTY_NOTICES](../THIRD_PARTY_NOTICES.md).
