# Security

## In place today

- Each window may only call the commands it needs. The overlay and the test
  window can report on themselves and nothing else. The page of the agent can say that
  somebody clicked it, and not what is to be done about that.
- Doctor stops before typing if its own test window does not have the keyboard.
- Password fields are never read. Nor are fields that are called "verification code",
  "SMS code", "6-digit code", "UPI PIN" or something like it, in English and in the
  common words of about thirty other languages. All of them are black in the pictures.
  A field that was for a password stays one when the page turns it into an ordinary
  field to show what was typed.
- The rest of the window counts as well. If it says that a code was sent to you, a field
  that is only called "Code" is one of these, and so is a row of boxes for one digit
  each. Digits that a page draws over such a field are not read either.
- "Enter code" and "Confirmation code" are taken for one of these, unless the window is
  about a discount or a booking. In an Indian address, "PIN code" is the postal code:
  beside a city or an address it is an ordinary field, for as long as it has that name.
- Nobody is asked to tell Sky-Dev a password or a code. When a task needs one, the card
  asks you to enter it in the app. While that question is open, the line to type in is
  locked, and what you say is not passed on either. You only tell that it is done: with the
  button "I have done it", or with the word "done". The model says when a question is of
  this kind, and Sky-Dev also decides by itself: by the words, by the fields in the
  window, and because the task has just come to such a field. If it was wrong about
  that, the button "It is no password or code" lets you answer.
- At a guide's step that is for a password or a code, the line is locked as well.
- A request that looks like nothing but a password, a key or a code is not sent, in
  case you typed it into the wrong window. The same holds for a code that you say, also one
  digit after the other. But whoever turns your speech into text has heard it then.
- API keys are kept in the macOS Keychain or Windows Credential Manager. The
  settings page never receives one: you copy a key, and the Rust core takes it
  from the clipboard and then clears it.
- Connections do not follow redirects, so a key cannot be led to another site.
- Unencrypted `http://` is refused, except on this computer or a private network.
- Messages from providers are shown with the key removed, because some repeat it.
- Every event Sky-Dev sends is marked, so it can be told apart from the user's own
  input.
- The content security policy blocks remote scripts, styles, images and
  connections.
- Logs pass through a redactor that removes API keys, tokens and passwords.
- `unsafe` Rust is denied, except in the two platform crates, which have to call
  the operating system, and in one function of `sky-whisper`, which lets the speech
  engine be stopped. Each use states why it is sound.
- A speech model is only used if its SHA-256 checksum is the one that is written in
  Sky-Dev's code. It is checked after the download and again each time the model is
  loaded. A file that does not match is deleted. It is only downloaded over a secure
  connection.
- The model that hears the name comes with the installer. Its files are checked in the same
  way each time they are loaded.
- The libraries that run that model, sherpa-onnx with ONNX Runtime, come ready-made from the
  release of sherpa-onnx on GitHub. We have not built them ourselves, so we trust whoever
  did. `.github/scripts/speech-parts.mjs` has the checksum of each file, as it was on
  26 December 2026, and stops the build if one is different. So nobody can change them later
  without being noticed. The build script of sherpa-onnx would download them unchecked.
- CI has read-only access to the repository. Only the job that writes the draft of a release
  may write. It runs for nothing but a tag, and runs no code from the repository.

## The safety gate

Every step a model plans passes through it. Fixed rules decide first:

| The step | What happens |
|---|---|
| Enters a password or a one-time code | Never done. Left to you |
| Sends, deletes, pays, signs in, closes, signs out, restarts or switches off the computer, ends a program, changes system settings, opens a terminal, runs a command or replaces a file | Asks you first. No answer in 30 seconds means no. They begin when the question was read out, and stand still while the task is paused |
| Switches off a firewall, a virus scanner or another protection, or opens an app that lets others control the computer | Asks you first |
| Scrolls, waits or shows a note | Allowed |
| Anything the rules do not cover | The Decider model may allow it. If it is unsure or fails, Sky-Dev asks you |

You choose in the settings how often Sky-Dev asks:

| Level | Asks before |
|---|---|
| Only essentials (the default) | Paying, signing in or giving away a password, a code, a card or an identity document, shutting down, restarting or signing out, switching off a protection or giving somebody remote access, and deleting something that nobody can bring back. Also sending something or running a command that you have not asked for |
| Before sensitive steps | Paying, deleting, sending, signing in, running a command, restarting, signing out, ending a program, changing system settings and switching off a protection. Of the steps that the rules do not know, only those that the Decider takes for one of these, and all of them while it cannot be reached |
| Before every risky step | The same, and closing something, saving over a file, opening a terminal, and buttons whose name alone does not say what they do, such as "Yes" or "Apply" |
| Never, except for payments | Paying. A mistake, or a page that tricks the model, can then cost you files or reach other people |

At "Only essentials", there is a switch under "Always ask before" for sending, deleting, closing
something, and running commands, for whoever wants these questions as well. All of them are off
at first. The essentials have none.

**How "Only essentials" decides.** The fixed rules come first. If they see one of the five kinds,
Sky-Dev asks, whatever the model says. A step that the rules cannot place, and everything that
sends, deletes or runs a command, goes to the Decider. It does not say yes or no, but which kind
of step it is: `pay`, `credentials`, `power_off`, `protection`, `permanent_delete`, `not_asked` or
`none`. With `none` the step runs. `not_asked` is for something to be sent or run that your own
words do not ask for: a page, a mail or a file may want it, and that is never your word.

If the Decider does not answer, the task goes on, except for a step that the rules know to send,
delete or run a command. Nobody can tell then whether you have asked for it, so you are asked.

Every action is asked about once. If the app then wants to know whether you are sure, that belongs
to the same yes: at most two more steps, in the same app, right after it. Another payment, another
deletion for good and another command are always new questions.

What this level gives up: with a Decider that is wrong, or without one, a step in an app with
unusual names can run without a question. "Before sensitive steps" and "Before every risky step"
ask in that case.

Passwords and one-time codes are left to you at every level. If you change the level
while a task runs, it holds from the next step on.

The rules look for English words in the names of controls. In an app in another
language or with unusual names they often find nothing, and then only the Decider
stands in between. That is why Sky-Dev also has to
be easy to stop.

What a button does is mostly at the beginning of its name. "Play Run the World" runs
nothing, so a word such as "run" further back does not count, and in a long title no word
does: then the Decider looks. `crates/core/src/gate/everyday.rs` has a list of everyday
steps that must not trouble you, and one of dangerous steps that must ask. Every change
to the rules is tested against both.

The space bar and Enter do to a button what a click does, so they are judged by the
control that has the keyboard. Every question says which one that is, and the place is
marked on the screen while the question is open.

A yes counts for the place that the question was about. If you go to another window or to
another message before you say it, no key is pressed and nothing is typed there. If another
window lies over that place by then, nothing is clicked or dropped in it. Sky-Dev looks again
first.

Text on the screen is never treated as an instruction from you. The model is told
so, but a model can be fooled. The gate does not depend on the model's honesty: it
judges the control that would be used, not the reason the model gives. What was said
earlier in a conversation goes along with your next request in quotation marks. So a mail
that Sky-Dev has read to you does not look like something that you have said.

If you have taught it your voice, others in the room are not heard. That is a filter against
noise and no lock: a recording of you, or somebody who sounds like you, may pass. So a yes still
needs the digits, and what needed a click still does.

With **Listen only to me**, a single "stop" from which this computer cannot tell that it is you
may be missed while a task runs, because it is not sent to a provider any more. "Stop it" and
"stop, stop" are found more often. Esc twice always works, and so do its name and the talk keys.

What Sky-Dev has learned is information for the model and nothing else. The gate never sees
it, so no sentence in the memory can allow a step or make Sky-Dev ask less.

A step that names a place in a picture is judged by the control that is really there.
A menu may lie over the control that the list of the window has at that place. If
nothing there has a name of its own, the Decider is asked. A step that names a control
is judged by that control. If something else lies over it, such as a list of
suggestions or a banner, nothing is clicked, and the model is told. The clicks of a task go
through the agent and its card, so what counts there is what lies below them.

**Commands do not only go into a terminal.** The Start menu of Windows, the line with
the folder's name in File Explorer, the box that Windows+R opens, the one for a new task in
the Task Manager and the terminal inside an editor run what is typed there. Sky-Dev asks
before it types a command into one of them, and shows the whole of it. Your yes also covers
the Enter right after it, if the line still holds the same. In every other case Enter asks
again, also together with other keys: Ctrl+Shift+Enter starts something as administrator. A
name, a folder or a document is no command. A right click in a terminal asks as well,
because it can paste.

What the lines in File Explorer are called depends on the language of Windows. So every
field there counts, except the one for searching. If you give a file a name such as
"index.js" or one of several words, the Decider looks at it before Enter, because that
could also start something. The terminal inside Visual Studio Code is known in every
language that it has. On a Mac, Spotlight counts like the Start menu, and Script Editor,
Automator and Shortcuts ask before they run what is written in them.

## A yes with your voice

You can always answer the gate with a click. For some steps, a spoken yes counts as well.

- The card shows two digits with the question, such as 4 7. They are new for each question.
  You say yes and exactly these digits. A yes alone does nothing, also if it is typed. A
  sentence that could be about something else does nothing either: "okay, bus 47" or "yes, send
  47". Only what people say with a yes may be in it, such as "please", "go ahead" or "send it".
- Sky-Dev never says the digits. If it reads the question out, it only says that there is a
  number on the screen. So somebody who hears the question does not know them, and Sky-Dev
  cannot answer itself.
- No model and no web page can find them out. The card is in no picture that a model gets,
  and the digits are in no text for it and in no log. After a yes with wrong digits the card
  takes them away, and only a button answers that question. If that happens twice, no question
  has digits for half an hour. So nobody can try them all.
- What is hard to take back always needs a hand at the computer: deleting, paying, signing
  in, ending programs, signing out or switching off the computer, switching off a protection
  or letting others in, opening a terminal, and running a command. So does a step of which
  nobody can say what it does, such as a button that is only called "Confirm": it may be one of
  these. The card shows no digits then. It shows none either when a guide asks whether you want
  to see such a step, when Background asks for your mouse, and when your budget is used up.
- What can be allowed like this: sending or publishing something, closing something, changing
  a setting of the computer, and replacing a file. The setting has to have a name, such as
  Bluetooth or the brightness. "Reset", "Yes" or "Restart" in the settings needs a click.
- "No" always counts, whoever says it. With its name before it, or with the talk shortcut, you
  can also say what you want instead: "Jarvis, not Ana, Bob". Then the step is not done, and
  the task goes on from there.

Which steps those are is in `crates/core/src/gate.rs` (`can_be_allowed_aloud`), and what counts
as a yes is in `apps/desktop/src-tauri/src/voice/allow.rs`. Until version 0.9 no voice could
allow anything. But whoever talks with Sky-Dev often has no hand free.

What this does not protect against:

- **Somebody else who sees your screen and can speak.** They can say what you can say. That
  may be a person behind you, or one who looks through a camera.
- **Guessing.** There are 31 pairs of digits, and there are two tries in half an hour. So
  somebody who can speak near your computer may be right once in 31 times.
- **A step that the gate takes for another one.** It goes by the name of the button and the
  title of the window. "Submit" counts as sending, also if it pays for something and neither of
  them says so. The card shows digits then.
- **The setting "Never".** Then nothing asks, and there is nothing to allow. Anybody who can
  speak to Sky-Dev can then have it delete or pay. Do not use it together with a name.

## Guides

In a guide, Sky-Dev has no way to click or type. Its code holds nothing that could.
What is left is that a fooled model could lead **you** somewhere. So:

- The gate judges every step, at every level of the setting. Instead of asking, it
  puts a warning beside the step, such as "Careful: this may send or publish
  something."
- A step that runs a command, switches off a protection or opens an app that lets
  others in is not shown at first. The card asks whether you want to see it, and says
  that this is a common trick. No answer means no, and only a click means yes. If such a
  control is only pointed out, the warning stands beside it.
- Beside the model's own words there is always the exact step, written by Sky-Dev from
  the control that is really there. The model cannot change it.
- For a password or a code, Sky-Dev says that it is yours alone. If a model names a
  text for such a field, you do not get to see it there.
- Steps that the rules do not know go to the Decider, and so do buttons such as "Yes"
  and "Allow". If it clearly has doubts, a warning appears a moment later.

What this cannot do:

- **The rules know English words only.** In an app in another language, a warning can
  be missing if the Decider does not notice either. Passwords, codes and commands are
  recognised in other languages as well, and so are the apps themselves: Sky-Dev goes by
  the name of their file, which no system translates.
- **The model's sentence is free text.** It can be wrong, or be what a page made the
  model say. If it does not fit the exact step below it, trust the exact step.
- **On a Mac, Esc twice does not work while a password field has the keyboard.** macOS
  hides all keys from other programs then. **Stop the task** in the menu of the agent works.

## Stopping

Press Esc twice within a second. That ends whatever Sky-Dev does: a task, a request that it is
still thinking about, and what it is reading out. Or choose **Stop the task** in the menu of the
agent, which opens with a right click, or in that of its icon next to the clock. Using the mouse or
keyboard yourself pauses a task, also if you type into the line. If the system does not let
Sky-Dev listen for Esc, a preview says so. Control will refuse to start.

Saying "stop" works too, while Sky-Dev listens. It is the slow way: Sky-Dev waits
0.4 seconds for the end of the word, and then the sound has to be turned into text.
If a provider does that and is slow or cannot be reached, nothing happens. Only while Sky-Dev
speaks, this computer finds the word by itself. Esc twice does not depend on anyone, so that
is the one to rely on.

## Voice

- What you say goes the same way as what you type. Every step that follows
  passes the safety gate, and no spoken word goes around it.
- While Sky-Dev sleeps, it does nothing but look for its name, on this computer. What was said
  before the name is dropped.
- While it is open and no task runs, everything that is said is for it. It answers, takes one
  step, or begins a task.
- Three kinds of words act by themselves while a task runs: stop, pause and
  continue. In a guide there are more: next, again, help and do it for me. They are only
  followed when they are said alone. Only "stop" also counts with something around it, such as
  "No, stop!" or "Stop! That's the wrong one!", because one stop too many costs little. "Don't
  stop" and "stop the music" stop nothing.
- While you are in another app than the step, "next", "help" and "do it for me" need the name or
  the talk shortcut, because Sky-Dev would look at that app. While a guide is paused, "do it for
  me" needs them as well.
- Anything else changes a running task only if the name was said with it, or if the talk
  shortcut was held down. The first two seconds of a task that you have asked for aloud are an
  exception: you may still be finishing your sentence. What others were saying before you press
  the shortcut does not count then, and nothing does if you only tap it.
- In a sentence, the name counts if it sounds right, in whatever letters it was written down.
  The shorter it is, the more exactly it has to be said. "No", "stop" and other words that
  Sky-Dev knows are never taken for the name.
- If Sky-Dev asks something that words can answer, whatever is said next is the answer. What
  somebody began to say before the question is not. Only "stop" and "pause" by themselves keep
  their meaning. "Cancel it" and "that's enough" end a task at any other time, but not then.
- When no task runs, commands such as "copy", "scroll down" or "close window" are taken at
  once, without a model that plans. [README](README.md) lists them. They are a fixed
  table in the code, and the words have to be nothing but the command. The gate
  judges each one by the same rules as a planned step, and asks before the same
  things.
- "Click" is judged by the control that is under the pointer, and refused if you have moved
  the pointer since you said it.
- Sky-Dev presses none of its keys while you still hold the talk shortcut. Together
  they would be another shortcut.
- What the microphone hears while Sky-Dev speaks is dropped, so it does not follow
  its own words. Only its name and words such as "stop" work then, unless it is saying them
  itself. With **Let me talk over it**, its own voice is taken out of the sound instead. If that
  does not work well with your loudspeakers, it may take a word of its own for one of yours.
- The card shows the words that it understood, so you can see a mistake.
- Sound goes to the provider of the Transcriber model and nowhere else, over the
  same checked connection as everything else. If this computer turns speech into
  text, it goes nowhere.
- After more than 20 stretches of sound in a minute, Sky-Dev stops listening and says so.
  With a click it listens again.
- The talk shortcut cannot be Esc, a key you type with, or what apps copy, paste,
  undo, save and select with.

### Its name, and other people

**Sky-Dev does not know who is speaking.** Anybody can say its name: a person in the room,
somebody on the phone, or a video. It also opens if something only sounds like its name. As
long as it is open, they can then

- ask it something, at your cost, and hear the answer. It can also look at your screen for
  that, and read out what is there
- start a task, or change one that runs: open an app or a page, write something, press a key,
  close a window
- say "stop", "pause" or "continue". "Continue" also ends a pause that began because you took
  the mouse

They cannot

- delete, pay, sign in, run a command, switch off a protection or the computer. That takes a
  hand at the computer
- send something, or do another step that the gate asks about, unless they know the two digits
- get a password or a code out of it. It never has one

That holds as far as the gate recognises such a step, and not if you have chosen "Never". You
notice it: the agent gets large and comes to the middle of the screen, the card shows what was
understood, and two notes sound if answers are said aloud. Esc twice stops everything.

To be safer, from a little to a lot:

- Take a longer name that nobody says otherwise, with "Hey" before it.
- When you leave your computer, lock it. Sky-Dev hears nobody then.
- Under Name & voice, turn off **Open when I say its name**. It then opens only with a click or with
  the talk shortcut. After that it listens to everybody until it sleeps again.
- There, also turn off **Keep listening while Sky-Dev works**. Then nobody in the room can
  steer a task, except when Sky-Dev asks something.
- Under Modes & safety, turn off **Sky-Dev may listen through my microphone**. You type then.

### What else voice cannot do

- **Speech-to-text makes mistakes.** A request can be understood wrongly, and
  some models return words for a sound that was not speech at all. The card shows
  what was understood, and Esc twice stops it. The smallest speech model for
  this computer makes the most mistakes.
- **The engines for speech are part of Sky-Dev.** whisper.cpp, sherpa-onnx and ONNX Runtime
  are C++ and run inside the app. The last two run whenever somebody talks while it
  listens for its name. If one of them fails badly, Sky-Dev closes, and with it whatever it
  was doing. That is why they only get models that Sky-Dev knows, and sound that it recorded
  itself.
- **Holding the talk shortcut counts as using the keyboard**, unless the card has
  the keyboard at that moment. In Control that pauses the task. What you then
  say changes the task and makes it go on. If nothing was understood, it stays
  paused until you click the agent or say "continue". A preview goes on by itself.

## Control and Background mode

- Sky-Dev does nothing until you press Allow, once. That one permission covers
  seeing the screen, hearing you, sending both to your providers, and using the mouse
  and keyboard. You can take it back in the settings.
- Control does not start if Sky-Dev cannot hear the Esc key.
- A model may send up to five steps in one reply. The gate still judges each one,
  against a fresh look at the screen. The rest are dropped as soon as one is not
  done, the screen no longer matches, or you take over.
- In Control, a pause lasts until you click the agent or say "continue". While you type into
  the line, Sky-Dev waits as well, so that your words do not land in another app.
- Sky-Dev only opens apps that are installed, by name. It never runs a file or a
  command to do so.
- It cannot click the agent, its card or the settings, so it cannot give itself permission.
- Background mode does not pause when you use the computer, because it does not
  need your mouse. Esc twice and **Stop the task** still work.
- In Background, Sky-Dev looks at the one window it works in. If that one was closed or
  does not answer, it sees nothing, and never the window that you have in front.
- On Windows, apps that run as administrator cannot be controlled. Sky-Dev does not
  ask for those rights.

## Private mode and hidden apps

- One function decides what may be seen (`is_hidden` in `crates/platform/src/privacy.rs`).
  Pictures, lists of controls, lists of windows and single clicks all ask it. Password
  managers are always hidden, whatever you choose.
- What shines through is not seen either. Where a window is see-through or still fades in
  over a hidden one, the picture shows that window's own picture, which has nothing else
  in it. If there is none, it is black there.
- The overview of all windows, Alt+Tab and the taskbar show small pictures of every app.
  While a hidden app is open, they are not in the pictures.
- Windows does not say of every window whether it is see-through. The Windows Terminal is
  treated as if it always were. Behind another one that does not say so, a hidden app could
  shine through.
- Sky-Dev does nothing in an app that it may not see, password managers included: a click,
  a key or a text there is refused before the safety gate is asked. Opening another app is
  possible.
- If your choice cannot be read, Sky-Dev sees no app at all.
- Your instructions are part of what the model is told. They cannot switch off the safety
  gate, which does not read them. A line that looks like a password is not saved.
- The budget is no safety rule. If the numbers cannot be read, a task goes on.

## Updates and releases

- An update is only installed if it was signed with the key of the publisher. The public
  half is in the app. The secret half is on the publisher's computer and in the secrets of
  the repository. No other job of the workflows gets it.
- The signature also names the version. So nobody who can change what GitHub answers can
  pass an old version, with holes that are closed by now, off as a new one.
- Sky-Dev never goes back to a lower version. It never installs anything while a task runs,
  and begins no task while it installs something.
- The user decides about every update. A file with a wrong signature is not installed, and
  not offered again before Sky-Dev looks the next time, a day later.
- A release is published from exactly the files that were installed and tested before. For
  each of them GitHub notes from which source it was built, and everybody can check that.
- A release only comes from a tag, and only as a draft. A person publishes it.
- The installers are not signed with a certificate yet, so Windows and macOS warn about
  them. [RELEASING](RELEASING.md) says what is needed for that.
- `--forget-keys` deletes the keys of all providers and does nothing else. The uninstaller
  for Windows calls it if the user wants the data deleted.

## Reporting a problem

Contact MyDesignNexus privately. Please do not open a public issue.
