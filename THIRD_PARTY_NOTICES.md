# Third-party notices

No third-party source code has been copied into this repository. It does hold two small
models and a dictionary by others, in the folder
[crates/wake/model](crates/wake/model/README.md). Sky-Dev hears its name and knows voices with them, so the
installer brings them along.

The packages Sky-Dev depends on are listed in `Cargo.lock` and
`apps/desktop/package-lock.json`. The licences of everything that is inside the
installed app come with it: open the settings, then **General**, then
**Open-source licences**. `apps/desktop/scripts/licences.mjs` puts them together
for each build, and stops the build if it finds a licence that is not allowed.

## Hearing the name

The program contains [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), under the
Apache License 2.0, and [ONNX Runtime](https://github.com/microsoft/onnxruntime) by
Microsoft, under the MIT licence. Both come ready-made from the release of sherpa-onnx,
and more than forty other parts are in them. The page in the app names each one with its
licence. None is under the GPL.

Three more things come along as files:

- [sherpa-onnx-kws-zipformer-zh-en-3M](https://github.com/k2-fsa/sherpa-onnx/releases/tag/kws-models),
  the model, under the Apache License 2.0
- [ResNet34 of WeSpeaker](https://github.com/wenet-e2e/wespeaker), which tells voices apart,
  under the Creative Commons Attribution 4.0 licence
- the [CMU Pronouncing Dictionary](https://github.com/cmusphinx/cmudict) by Carnegie Mellon
  University, under [its own licence](crates/wake/model/en.phone.licence.txt), which is like
  the BSD licence with two conditions

## Taking its own voice out of the microphone

The program contains these two, both written in Rust:

- [sonora](https://github.com/dignifiedquire/sonora), under the BSD licence with three
  conditions. It is the echo canceller of Google's [WebRTC](https://webrtc.org), carried
  over to Rust, and has parts of RNNoise, PFFFT and Takuya Ooura's FFT in it. WebRTC also
  comes with a [grant of patents](https://webrtc.googlesource.com/src/+/refs/heads/main/PATENTS)
  from Google.
- [earshot](https://github.com/pykeio/earshot), which tells voices from other sound, under
  the MIT licence. Its small model is part of the code.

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
