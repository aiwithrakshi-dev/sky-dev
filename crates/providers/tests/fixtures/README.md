# Test replies

- `live/` was recorded from the real services on 24 December 2026. The errors
  come from keys that are deliberately invalid.
- `documented/` comes from the providers' documentation, because recording a
  successful reply needs a paid key. The OpenAI and OpenRouter streams join
  documented events into one complete reply.
- `live/openrouter-speech-models.json` is three of the forty models OpenRouter
  listed at `audio/transcriptions/models` on that day, unchanged. That list is
  public.
- The two `*-transcription.json` files are the example replies in OpenAI's and
  OpenRouter's API references for `audio/transcriptions`.
- `live/elevenlabs-bad-key.json` was recorded on 26 December 2026. It names the
  number of the request, which leads nowhere.
- `documented/elevenlabs-*.json` are the examples in ElevenLabs' `openapi.json`,
  shortened, with a second page of voices and the length of the sound added.
- Errors of ElevenLabs that need a good key are written in the tests, in the
  form that its documentation and reports of its users show.
