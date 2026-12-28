# Sky-Dev

A voice agent for your desktop, on macOS and Windows, by MyDesignNexus. You call it by a
name that you give it, and talk with it, or type. If there is something to do on the
computer, it looks at the screen, plans with a model you choose and pay for directly, and
clicks and types for you.

It works on a task in one of four ways. You choose one in the settings, under Modes & safety:

| | What it does |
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

**New versions.** Once a day Sky-Dev asks GitHub whether there is a newer one. If so, it
offers it when you open it, and in the settings. One click installs it. Your settings, keys
and history stay. Sky-Dev never updates by itself, and you can turn the daily look off under
About.

**Removing it.** On Windows, remove it under Settings, Apps. If you tick "Delete the
application data", your settings, history, speech models and keys are deleted as well. On a
Mac, first run this in the Terminal to delete the keys, then put Sky-Dev into the bin:

```sh
/Applications/Sky-Dev.app/Contents/MacOS/sky-dev --forget-keys
```

Its data is in the folders `com.aiwithrakshi.Sky-Dev` under `~/Library/Application Support`,
`~/Library/WebKit`, `~/Library/Caches` and `~/Library/Logs`.

## The first time

The settings open by themselves. Do this once:

1. **Models:** connect an AI provider with your own key, and choose a Planner and a Decider.
2. **Voice:** choose your language, and give Sky-Dev a name, such as "Hey Jarvis". Right
   below the language it says who turns what you say into text, or what is missing for that.
   Without it, you can still type.
3. Click the round agent in the corner of your screen, and press **Allow**. It asks this
   only once.

## Using it

The agent is a small round picture in the bottom right corner. There it sleeps. When you say
its name, or click it, it comes to the middle, gets larger and listens. While it works on a
task it is in the corner again, and it comes back when it has a question or is done. It stays in
the corner if you have to sign in yourself, or if it would cover what it has marked for you.

Above it, a card shows what you said, what it answers and what it does right now. The card
goes away by itself.

| You want to | Do this |
|---|---|
| Open it | Say its name. Or click it, hold the talk shortcut, or use the icon next to the clock |
| Talk with it | Just talk, for as long as it is open |
| Type | Right-click the agent, then **Type…**. Or press the talk shortcut only for a moment. Enter sends, Esc puts the line away |
| Make it quiet | Say "stop" or its name, click it, or press the talk shortcut |
| Pause a task | Say "pause" or click it. In Control it also waits as soon as you use the mouse or keyboard |
| Go on | Say "continue" or click it |
| Stop it | Press Esc twice. That ends a task, and also what it is thinking about or reading out. Or say "stop", or right-click the agent, then **Stop the task** |
| Close it | Say "bye", "close" or "go to sleep", or click it. After 30 quiet seconds it closes by itself |
| Open the settings | Right-click the agent, then **Settings…** |

The talk shortcut is Ctrl+Space until you change it under General.

A click does what makes sense at that moment. If you leave the pointer on the agent, it says
what that is. The picture says what Sky-Dev does:

| You see | It |
|---|---|
| The sun, half below the horizon | Sleeps |
| The horizon rises with your voice | Listens |
| The sun rolls along the horizon | Thinks |
| The horizon moves in waves | Speaks |
| The sun goes around the edge | Works on a task |
| A question mark | Asks you something. The card says what |
| The sun rests at the right end | Waits until you have done a step yourself |
| Two upright lines | Is paused |
| An exclamation mark | Cannot listen. The card says why |
| A line through the picture | Does not hear you. While it sleeps: not even its name |

It only asks before the essentials: paying, signing in, shutting down, switching off a protection,
and deleting something for good. More about that under [Allowing a step](#allowing-a-step).

## Talking with it

Once it is open, everything you say is for Sky-Dev. If there is nothing to do on the
computer, it simply answers, without looking at your screen. If there is something to do or
to look at, it begins a task. It remembers the last things that you have talked about, so you
can go on with "and tomorrow?". After ten minutes without a word, it begins anew.

While it works on a task, a few words act at once: "stop", "pause" and "continue". You can also
call out "No, stop!" For anything else, say its name first: "Jarvis, send it to Bob instead". Or
hold the talk shortcut while you speak. If it asks you something, just answer.

### Your language

Under Voice you choose one language for everything: English, Hindi or Kannada. Sky-Dev hears,
thinks and speaks in that one only. If you speak another one, it asks you for the one that
you have chosen. The settings themselves are in English.

Something has to turn what you say into text:

| | This computer | A provider |
|---|---|---|
| How | Under Providers & models, download a speech model, once. The smallest is 78 MB | Under Name & voice, set up ElevenLabs. Or under Providers & models, choose a Transcriber |
| Where the sound goes | Nowhere | To the provider |
| What it costs | Nothing | What the provider charges |
| What it needs | A processor with AVX2. Most PCs since 2013 have it, but many with a Celeron or Pentium do not. Every Mac that runs macOS 13 will do | A key, and internet |
| Languages | English. The largest model also knows some Hindi. For Kannada, Sky-Dev does not use them: they get nearly every word wrong | Those that its model knows. ElevenLabs knows all three |

On this computer, the larger models make fewer mistakes and take longer. **Test** says how
long.

### Its name

Under Name & voice you type what you call it, in English, Hindi or Kannada letters. Take a name that
you do not say otherwise. **Try it** shows whether it hears you.

Call it with "Hey" or "Open" before the name. In our tests with voices of computers, it then
heard about nine of ten calls, and only every fourth one of the name alone. If you type a single
word, both work: "Hey Nexus" and "Nexus". If it does not hear you, choose **Easily** under **How
it hears its name**. If it opens although nobody has called it, choose **Only when I say it
clearly**.

- As long as it sleeps, it listens for this name and for nothing else, on your computer.
- You can say what you want in the same breath: "Hey Jarvis, open my mail".
- Many words sound like a short name. So say "Hey" before a name such as "Neha" also while
  Sky-Dev works, most of all if you have typed the name in English letters and speak Hindi or
  Kannada.
- It cannot tell your voice from another one. [SECURITY](SECURITY.md) says what follows from
  that.
- If you turn off **Open when I say its name**, the microphone is off while it sleeps.
- While it listens for its name, your system shows that the microphone is in use. Music in a
  wireless headset can sound worse then.
- While your computer is locked or its displays are off, the microphone is off too, and
  Sky-Dev does not hear its name. So your computer can still go to sleep by itself.

### Its voice

Until you change that, it speaks with the voice of your computer. For Hindi and Kannada, your
system needs a voice that knows the language. Microsoft has none for Kannada.

With **ElevenLabs** it has a voice that sounds like a person. Under Name & voice, paste your key,
type the ID of a voice or choose one of yours, and press **Save and test**. You hear a
sentence. From then on, ElevenLabs speaks. If nothing turns what you say into text yet, it does
that too. A voice from its Voice Library needs a paid plan there. If ElevenLabs does not work, the voice of
your computer speaks, and the card says why.

If you ask aloud, Sky-Dev answers aloud. What you type is answered on the card only. If the
result of a task is long, it reads out the beginning. To keep it quiet, turn off **Say answers
aloud**.

### When it listens

| When | What it listens for |
|---|---|
| It sleeps | Its name, if it has one. Otherwise the microphone is off |
| It is open | Everything you say |
| It works on a task | "stop", "pause" and "continue". In a guide also "next", "again", "help" and "do it for me". With its name first, everything |
| It has asked you something | Your answer |
| It speaks | Its name, and words such as "stop". Otherwise it would hear itself |
| You hold the talk shortcut, in any app | Everything you say |

**If it takes a television or other people for you**, teach it your voice: open the settings,
**Voice**, **Teach it my voice**, and read three sentences aloud in a quiet room. From then on
it listens only to you. Hold the talk shortcut if it does not know you once, for example with a
cold. A "stop" counts from everybody.

You can change this under Name & voice, and the second one under Voice:

- **Open when I say its name**
- **Keep listening while Sky-Dev works.** Without it, only its name, the talk shortcut and
  your answers work during a task.
- **Let me talk over it.** Then it stops speaking as soon as you talk. If it interrupts
  itself, turn it off again.
- **Show it in the corner while it sleeps**

A spoken "stop" is slower than Esc twice: during a task, Sky-Dev waits 0.4 seconds for the
end of the word, and then for the text. [PRIVACY](PRIVACY.md) says where the sound goes.

### Commands that happen at once

These need no plan from a model, so Sky-Dev does them as soon as it has the words. They have
to be said by themselves:

| Say | What happens |
|---|---|
| "Scroll down", up, left or right. Also "a bit" or "a lot" | The wheel turns where the pointer is |
| "Scroll to the top", "to the bottom", "page up", "page down" | The page moves |
| "Copy", "paste", "cut", "undo", "redo", "select all", "save", "find" | The usual shortcut |
| "New tab", "close tab", "next tab", "previous tab", "reopen tab", "new window" | The same |
| "Refresh", "go back", "go forward", "zoom in", "zoom out", "full screen", "print" | The same |
| "Close window" | It closes. Sky-Dev asks first if you chose to be asked before every risky step |
| "Click here", "double-click", "right-click" | A click where the pointer is |
| "Type see you at five" | Those words, where the keyboard is |
| "Again" | The command before it once more, within 20 seconds |
| "Press Control C", "press Enter" | Those keys |
| "Open Notepad", "switch to Calculator" | The app opens, or its window comes to the front |

- The most common ones also work in Hindi and Kannada, such as "नीचे स्क्रॉल करो" and
  "ಕಾಪಿ ಮಾಡು". So does opening an app: "क्रोम खोलो" and "ಕ್ರೋಮ್ ತೆರೆ".
- They pass the same safety gate as every other step.
- While a task runs they are not taken, because the task has the mouse.
- They use the mouse and keyboard, also if you have chosen Background. With Preview or Guide,
  Sky-Dev only says what would happen.
- They never act on Sky-Dev's own windows.
- "Click" happens where the pointer was when you had said it. If you have moved it further
  since then, nothing is clicked.
- If there is no app or window of that name, the words become a task.

## Allowing a step

Before an essential step, Sky-Dev asks. Under Modes & safety you choose whether it asks more often. The card shows exactly what it is about to do, and two
buttons. No answer in 30 seconds means no. If the question is read out, you get the time for
that on top.

- **With a click.** That always works.
- **With your voice**, if the card shows two digits. Say "yes" and these digits: "yes, four
  seven". Sky-Dev never reads them out, so only somebody who sees your screen knows them. After
  a yes with wrong digits, only a click counts for that question. After the second one, only
  clicks count for half an hour.
- Deleting, paying, signing in, running a command, and switching off the computer or
  something that protects it always need a click. So does a step of which nobody can say what
  it does. The card shows no digits then.
- "No" always works, without digits. With its name before it, you can also say what you want
  instead: "Jarvis, not Ana, Bob".

Sky-Dev never types passwords or codes. When one is needed, it asks you to enter it in the
app. After that, say "done" or press **I have done it**.

## Being shown how

Choose **Guide** in the settings, or just begin with "show me how", "how do I" or "what does
this button do". Then Sky-Dev guides you for that one request, also if you have chosen Control
or Background.

**If you ask about something**, Sky-Dev frames or circles it on the screen, writes a few words
beside it, and answers. The drawings go away with your next click or key in an app, or after
two minutes. After a task in Background no click takes them away, because you were busy with
something else: they stay for the two minutes, or until you press **Clear marks**.

**If you ask how something is done**, it shows you one step after the other:

1. It frames the place, and says what to do in your language. Below that it always writes the
   exact step itself, in English, such as: Click the button "Insert".
2. You do it. Sky-Dev notices, and shows the next step. You can also press **I did it**, click
   the agent, or say "next".
3. If you do something else, it waits a few seconds, looks again and goes on from there. If
   you switch to another app, it waits until you come back, without looking. **Go on here**
   tells it to go on where you are now.

| On the card | What it does |
|---|---|
| **I did it** | Goes on, if Sky-Dev did not notice |
| **Go on here** | In the same place, while you are in another app: goes on there |
| **Show again** | Draws the step anew and reads it out |
| **I need help** | Has the step explained in another way |
| **Do it for me** | Starts the same request in Control, with everything you have said about it since |
| **Clear marks** | Takes the drawings off the screen. The guide goes on |

Click the card to see all of them: while you work in your app, it is only one line. Say
"pause" if you want to do something else for a while. Until you say "continue" or click the
agent, Sky-Dev draws, notices and looks at nothing.

You can ask something at any time: with its name first, with the talk shortcut, or typed.

In a guide, Sky-Dev never clicks or types. It ends after 40 steps, after an hour, or after ten
minutes without any sign of you.

"Clear marks" is also a small button at the bottom of the screen after an answer, a line in
the menus of the agent and of its icon, and something you can say.

Sky-Dev does not notice everything. Scrolling with two fingers on a touchpad, for example, is
not told to other programs in every app. **I did it** always works.

## Making it yours

All of this is in the settings.

| Page | What you can set |
|---|---|
| **General** | Start at login, which is on once you have set it up, a dark or a light window, the talk shortcut, and whether the card stays after a task |
| **Providers & models** | Your AI providers, and which model does what |
| **Modes & safety** | What Sky-Dev does with a task, what it may do, and when it asks first. The pace: one step at a time, normal, or as quick as the apps allow. After how many steps or minutes a task ends |
| **Voice** | Its language, **your voice**, so that it does not listen to anybody else, and the microphone |
| **Name & voice** | What you call it, the voice that it speaks with, how fast it speaks, and when it talks |
| **Privacy** | **Private mode**: Sky-Dev sees one app, and everything else is black. Or a list of **apps that are never seen**. How sharp the pictures are: sharper ones cost more |
| **Instructions** | What you always want, such as "Write in British English", and notes for single apps. Your AI provider gets them with everything you ask |
| **Memory** | What it has learned from you. You can take away any of it |
| **Usage** | What it has cost today and in the last seven days. A **budget** for the day: when it is used up, a task waits and asks whether it goes on |
| **History** | What you asked, the steps, how it ended and what it cost, only on this computer. You can search it, save it as a table, let old tasks go by themselves, or delete all of it |
| **Doctor** | Tests whether everything works on this computer |
| **About** | Which version this is, updates, and the open-source licences |

A guide has limits of its own: 40 steps and an hour. Requests whose price is not known,
such as those to your own server, do not count for the budget. Nor does a question that you go
on with before it was answered: your provider may charge something for the first half, but does
not say how much.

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

The libraries that hear the name come ready-made. The first build downloads them from GitHub,
about 130 MB on Windows and 23 MB on a Mac, but does not check what it gets. To have them
checked, get them first with our own script, and set in the environment what it prints. The
top of the script says which other computers it knows:

```sh
node .github/scripts/speech-parts.mjs speech-parts x86_64-pc-windows-msvc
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
- [Tests by hand](../tests/manual.md): ten everyday tasks, guides, voices, and what no
  machine can test

## Licence

[MIT](../LICENSE). The licences of the open-source parts are in the app, under Settings,
About, Open-source licences. See also
[THIRD_PARTY_NOTICES](../THIRD_PARTY_NOTICES.md).
