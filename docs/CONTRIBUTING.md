# Contributing

Run these before you commit. CI runs the same checks on macOS and Windows.

```sh
cd apps/desktop
npm run lint
npm test
npm run build
cd ../..
node --test ".github/scripts/*.test.mjs" "apps/desktop/scripts/*.test.mjs"
cargo fmt --all --check
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --keep-going
cargo test --workspace
```

The first build gets the ready-made libraries that hear the name. [README](README.md) says how
to have them checked. What no machine can test, such as real voices, is in
[tests/manual.md](../tests/manual.md).

## Rules

- Do not copy code, names, icons, wording or layouts from ChatGPT or Skydive.
- If you reuse MIT code, add its notice to `THIRD_PARTY_NOTICES.md`.
- Read the current documentation before using a crate or a provider API.
- No stubs or mocks in shipped code. `todo!`, `unwrap` and `panic!` fail CI.
- Never log, commit or send to the webview anything secret.
- An error shown to the user says what happened and what to do next.
- What Sky-Dev says or understands by itself exists in English, Hindi and Kannada. Whoever
  changes one of them changes all three, and asks somebody who grew up with the language.
- Never log what somebody says, what they are answered, or the name that they gave Sky-Dev.
