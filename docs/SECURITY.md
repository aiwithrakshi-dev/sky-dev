# Security

## In place today

- The webview may call one command, `app_info`. Everything else is refused.
- The content security policy blocks remote scripts, styles, images and
  connections.
- Logs pass through a redactor that removes API keys, tokens and passwords.
- `unsafe` Rust is denied. The platform crates will need exceptions in Phase 1,
  each with a written reason.
- CI has read-only access to the repository.

## Planned

The safety gate, stop, takeover and credential storage arrive with Phases 2
and 3. Until then Sky-Dev has no keys to protect and no way to act.

## Reporting a problem

Contact MyDesignNexus privately. Please do not open a public issue.
