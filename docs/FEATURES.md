# Feature inventory

What OpenAI Skydive and Freefall do, compared with what Sky-Dev will do.

**How this was made.** From public pages only, read on 23 December 2026. No
OpenAI binary was downloaded, unpacked or decompiled, and no Freefall source
code was copied. Everything here is a description in our own words.

Sources:

- [S1] OpenAI, [Meet Skydive](https://openai.com/index/meet-skydive/)
- [S2] ChatGPT Learn, [Skydive](https://learn.chatgpt.com/docs/features/skydive)
- [S3] OpenAI Help Center, [Using Skydive on Mac and Windows](https://help.openai.com/en/articles/20001745-using-skydive-on-your-mac)
- [F] [Freefall README](https://github.com/walidboulanouar/freefall) (MIT)

These are the vendors' own claims. None were tested here.

## Bring your own model

This is the main difference between the three products.

| | Skydive | Freefall | Sky-Dev (planned) |
|---|---|---|---|
| How you pay | ChatGPT Pro or Business Premium usage [S2] | Your own provider bill | Your own provider bill |
| Your own API key | Not mentioned in S1 to S3 | Yes [F] | Yes, Phase 2 |
| OpenAI | Built in, OpenAI models only | Yes | Yes |
| Anthropic (Claude) | No | Yes | Yes |
| OpenRouter | No | Yes | Yes |
| Google Gemini, DeepSeek | No | Direct | Through OpenRouter |
| Local models | No | Ollama, LM Studio, vLLM | Any OpenAI-compatible URL |
| Different model per job | No | Planner, decider, speech | Planner, Decider, Transcriber, and a voice of ElevenLabs |

## Skydive features and where they land in Sky-Dev

| Skydive feature | Source | Sky-Dev | Phase |
|---|---|---|---|
| Speak or type a request, and switch mid-session | S1, S2 | F1 | 3, 5 |
| Global shortcut opens it from any app | S2, S3 | F1. Also by a name that you give it | 1, 11 |
| New instructions while it is working | S1, S2 | F1 | 3 |
| Starts acting before you finish speaking | S1, S2 | Not in the spec. We send when you stop speaking or let go of the key | 9 |
| Live video of the screen, not single screenshots | S1 | F2 sends changed frames only. Provider chat APIs take images, not video | 1, 3 |
| Click, type, scroll and move between apps | S1, S2 | F3, F4 Control | 4 |
| Guides you through an app instead of acting | S1, S3 | F4 Guide. Sky-Dev notices when you have done a step | 6 |
| Text, drawings and annotations over the screen | S1, S2 | F5. Frames, circles, arrows and notes that follow what they point at | 1, 6 |
| Clear a drawing by asking or with a close button | S3 | F5. Also in the menus of the agent and of its icon | 6 |
| Restyle on-screen text by asking | S1 | Not in the spec | - |
| Stop button, and Esc twice within one second | S1, S2 | F8. Esc twice, "stop", or the menu of the agent. A click pauses | 3, 11 |
| Moving the mouse or typing takes over | S1, S2 | F8 Takeover | 3 |
| Pauses for review before sending or deleting | S1 | F8, with more action classes | 3 |
| Custom instructions | S2, S3 | F9 | 7 |
| Three action speeds | S3 | F9 Careful, Normal, Fast | 7 |
| Model speed tier | S2 | Choose a faster model per role | 2 |
| Usage notices, and a pause at 50% of allowance | S3 | F7 meter and daily budget | 2, 7 |
| Mute the microphone and type | S3 | F6. A click closes the agent. Then it only listens for its name, or not at all. Typing always works | 5, 11 |
| Memory, with a reset | S2 | Only the last things that were said, for ten minutes | 11 |
| Guided permission setup | S3 | F10 | 1 |
| macOS 26 or later, Windows 10 2004 or later | S2 | macOS 13 or later, Windows 10 22H2 or later | - |

## Freefall features worth learning from

| Freefall feature | Sky-Dev |
|---|---|
| Works inside an app while your pointer stays still | F4 Background, on both systems |
| Dry run that plans and sends nothing | F4 Preview |
| Instant commands that skip the model | F6. "Stop", "pause" and "continue", and single steps such as "scroll down", also in Hindi and Kannada. They skip the Planner, and pass the safety gate |
| Separate fast model for yes/no and risk questions | F7 Decider |
| Acts on accessibility elements by ID, re-checked before use | F2, F3 |
| Private mode for one app; password managers blacked out | F2 |
| Local speech-to-text, checksum verified | F6, on both systems. Three sizes of Whisper, checked every time they are loaded |
| Per-stage latency log | Quality bar |
| Local MCP server with a bearer token | Phase 9, only on request |
| Always-on realtime voice session | Phase 11. While it is open you talk with it as in a conversation. It uses no realtime model: speech becomes text, and the answer is read out |
| Notes that apply to one app only | Not in the spec |
| No-key demo model | Used in tests only (Phase 3 scripted planner) |

## Where Sky-Dev goes further

- The full mode set is planned for both systems. Freefall calls its Windows
  build a preview [F].
- Text on screen that gives orders is treated as data, and the user is asked.
- System settings, shell commands and overwriting files need confirmation too.
- A daily budget pauses work before it continues spending.

## Limits to expect

- **Speed.** OpenAI says it rebuilt its inference stack for Skydive [S1].
  Sky-Dev calls ordinary provider APIs, so each planning step waits for a model
  reply. Instant commands are the only part that can feel immediate, and even they
  wait for speech-to-text.
- **Shortcut.** Ctrl+Space is already used by code editors and by some keyboard
  input methods. Skydive uses Ctrl+Shift+Space on Windows [S2].
