# Security

## In place today

- Each window may only call the commands it needs. The overlay and the test
  window can report on themselves and nothing else.
- Doctor stops before typing if its own test window does not have the keyboard.
- Password fields are never read.
- Every event Sky-Dev sends is marked, so Phase 3 can tell it from the user's
  own input.
- The content security policy blocks remote scripts, styles, images and
  connections.
- Logs pass through a redactor that removes API keys, tokens and passwords.
- `unsafe` Rust is denied, except in the two platform crates, which have to call
  the operating system. Each use there states why it is sound.
- CI has read-only access to the repository.

## Planned

The safety gate, stop, takeover and credential storage arrive with Phases 2
and 3. Until then Sky-Dev has no keys to protect, and only acts when you press a
button in Doctor.

## Reporting a problem

Contact MyDesignNexus privately. Please do not open a public issue.
