# Third-party notices

No third-party source code has been copied into this repository.

The packages Sky-Dev depends on are listed in `Cargo.lock` and
`apps/desktop/package-lock.json`. The licences of everything that is inside the
installed app come with it: open the settings, then **General**, then
**Open-source licences**. `apps/desktop/scripts/licences.mjs` puts them together
for each build, and stops the build if it finds a licence that is not allowed.

## Speech to text on this computer

The program contains these two, which `whisper-rs` builds from source:

- [whisper.cpp and ggml](https://github.com/ggml-org/whisper.cpp), under the MIT
  licence below
- [whisper-rs](https://codeberg.org/tazz4843/whisper-rs), which is in the public
  domain (Unlicense)

Sky-Dev does not contain a speech model. If you press **Download**, it gets one from
[ggerganov/whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp) on Hugging
Face. Those are OpenAI's [Whisper](https://github.com/openai/whisper) models in
another file format, under the MIT licence.

```
MIT License

Copyright (c) 2023-2024 The ggml authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
