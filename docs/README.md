# Sky-Dev

A desktop voice-and-screen agent for macOS and Windows, by MyDesignNexus. You
say or type what you want. Sky-Dev looks at the screen, plans with a model you
choose and pay for directly, and clicks and types for you.

**Status: Phase 2.** Sky-Dev can capture the screen, use the mouse and keyboard,
read the controls in a window and draw over the screen. It can also use models
from Anthropic, OpenAI, OpenRouter and servers such as Ollama, with your own
keys. The settings have a page to test each part. It cannot do tasks yet: the
agent arrives in Phase 3.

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
