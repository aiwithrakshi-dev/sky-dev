# Sky-Dev

A desktop voice-and-screen agent for macOS and Windows, by MyDesignNexus. You
say or type what you want. Sky-Dev looks at the screen, plans with a model you
choose and pay for directly, and clicks and types for you.

**Status: Phase 4.** Give Sky-Dev a task, and it looks at your screen, plans each
step with your own model, and works in one of three modes:

| Mode | What it does |
|---|---|
| Preview | Shows each step on the screen. Touches nothing |
| Background | Works in one window. Your mouse and keyboard stay yours |
| Control | Uses the mouse and keyboard |

Sky-Dev opens as one small pill. The first time, it asks once whether it may use
the computer. After that you type a task and press Play. Pause holds it, and Stop
or Esc twice ends it. It asks before dangerous steps, such as paying, deleting or
sending. Voice is Phase 5.

## Run it

You need:

- Node.js 22 or later
- Rust, through [rustup](https://rustup.rs). The right version installs itself.
- Windows: Microsoft C++ Build Tools with "Desktop development with C++"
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
- [Ten everyday tasks](../tests/manual.md): how Control and Background are tested

## Licence

[MIT](../LICENSE)
