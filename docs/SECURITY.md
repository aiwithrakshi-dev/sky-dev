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
- Every event Sky-Dev sends is marked, so Phase 3 can tell it from the user's
  own input.
- The content security policy blocks remote scripts, styles, images and
  connections.
- Logs pass through a redactor that removes API keys, tokens and passwords.
- `unsafe` Rust is denied, except in the two platform crates, which have to call
  the operating system. Each use there states why it is sound.
- CI has read-only access to the repository.

## Planned

The safety gate, stop and takeover arrive with Phase 3. Until then Sky-Dev only
acts when you press a button in Doctor.

## Reporting a problem

Contact MyDesignNexus privately. Please do not open a public issue.
