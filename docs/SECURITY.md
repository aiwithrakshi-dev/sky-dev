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

## Control and Background mode

- Control is off until you turn it on in the settings. It does not start if
  Sky-Dev cannot hear the Esc key.
- In Control, a pause lasts until you press Continue.
- Sky-Dev only opens apps that are installed, by name. It never runs a file or a
  command to do so.
- It cannot click its own panel or settings, so it cannot give itself permission.
- Background mode does not pause when you use the computer, because it does not
  need your mouse. Esc twice and Stop still work.
- On Windows, apps that run as administrator cannot be controlled. Sky-Dev does not
  ask for those rights.

## Reporting a problem

Contact MyDesignNexus privately. Please do not open a public issue.
