# Security

## In place today

- Each window may only call the commands it needs. The overlay and the test
  window can report on themselves and nothing else.
- Doctor stops before typing if its own test window does not have the keyboard.
- Password fields are never read.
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
  the operating system. Each use there states why it is sound.
- CI has read-only access to the repository.

## The safety gate

Every step a model plans passes through it. Fixed rules decide first:

| The step | What happens |
|---|---|
| Enters a password or a one-time code | Never done. Left to you |
| Sends, deletes, pays, signs in, closes, changes system settings, runs a command or replaces a file | Asks you first. No answer in 30 seconds means no |
| Scrolls, waits or shows a note | Allowed |
| Anything the rules do not cover | The Decider model may allow it. If it is unsure or fails, Sky-Dev asks you |

You choose in the settings how often Sky-Dev asks:

| Level | Asks before |
|---|---|
| Before dangerous steps (the default) | Paying, deleting, sending, signing in, running a command and changing system settings. Also whatever the Decider finds risky |
| Before every risky step | The same, and closing something or saving over a file |
| Never | Nothing. A mistake, or a page that tricks the model, can then cost money or files |

Passwords and one-time codes are left to you at every level.

The rules look for English words in the names of controls. In an app in another
language or with unusual names they often find nothing, and then only the Decider
stands in between. That is why Sky-Dev also has to
be easy to stop.

Text on the screen is never treated as an instruction from you. The model is told
so, but a model can be fooled. The gate does not depend on the model's honesty: it
judges the control that would be used, not the reason the model gives.

## Stopping

Press Esc twice within a second, use Stop in the panel, or Stop in the tray menu.
Using the mouse or keyboard yourself pauses a task. If the system does not let
Sky-Dev listen for Esc, a preview says so. Control mode will refuse to start.

Saying "stop" works too, while Sky-Dev listens. It is the slow way: Sky-Dev waits
0.4 seconds for the end of the word, and then your provider has to turn the sound
into text. If the provider is slow or cannot be reached, nothing happens. Esc
twice does not depend on anyone, so that is the one to rely on.

## Voice

- What you say goes the same way as what you type. Every step that follows
  passes the safety gate, and no spoken word goes around it.
- A question about permission is answered with a click. Saying "yes" or "allow"
  does nothing.
- Three kinds of words act by themselves, and only while a task runs: stop,
  pause and continue. They are only followed when they are said alone.
- Anything else is a request. It needs two words or more, and starts a task only
  when none is running. A running task is changed by voice only while the talk
  shortcut is held down.
- Sky-Dev shows the words it understood whenever it did not simply follow them,
  so you can see a mistake.
- Sound goes to the provider of the Transcriber model and nowhere else, over the
  same checked connection as everything else.
- After more than 12 stretches of sound in a minute, Sky-Dev stops listening
  until you turn it on again.
- The talk shortcut cannot be Esc, a key you type with, or what apps copy, paste,
  undo, save and select with.

What voice cannot do:

- **It does not know who is speaking.** While it listens, another person, or a
  video that is playing, can start a task or say "stop", "pause" or "continue".
  "Continue" also ends a pause that began because you took the mouse. The safety
  gate still asks before dangerous steps, and passwords are still left to you.
  If that is not enough where you work, turn off both kinds of listening in the
  settings and use the talk shortcut only.
- **Speech-to-text makes mistakes.** A request can be understood wrongly, and
  some models return words for a sound that was not speech at all. The bar shows
  the task that was started, and Esc twice stops it.
- **Holding the talk shortcut counts as using the keyboard**, unless the bar has
  the keyboard at that moment. In Control that pauses the task. What you then
  say changes the task and makes it go on. If nothing was understood, it stays
  paused until you press Play or say "continue". A preview goes on by itself.

## Control and Background mode

- Sky-Dev does nothing until you press Allow, once. That one permission covers
  seeing the screen, sending it to your provider, and using the mouse and
  keyboard. You can take it back in the settings.
- Control does not start if Sky-Dev cannot hear the Esc key.
- A model may send up to five steps in one reply. The gate still judges each one,
  against a fresh look at the screen. The rest are dropped as soon as one is not
  done, the screen no longer matches, or you take over.
- In Control, a pause lasts until you press Play.
- Sky-Dev only opens apps that are installed, by name. It never runs a file or a
  command to do so.
- It cannot click its own panel or settings, so it cannot give itself permission.
- Background mode does not pause when you use the computer, because it does not
  need your mouse. Esc twice and Stop still work.
- On Windows, apps that run as administrator cannot be controlled. Sky-Dev does not
  ask for those rights.

## Reporting a problem

Contact MyDesignNexus privately. Please do not open a public issue.
