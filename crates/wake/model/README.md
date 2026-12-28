# The models that hear the name and know the voice

`sky-wake` listens for the name with these files. The installer brings the whole
folder along, as `wake`.

- `encoder-*.onnx`, `decoder-*.onnx` and `joiner-*.onnx` are the three parts of a
  small model that hears single sounds of English and Chinese.
- `tokens.txt` lists these sounds with their numbers.
- `en.phone` says how 126,052 English words sound.
- `wespeaker_en_voxceleb_resnet34.onnx` tells voices apart. It is another model, see below.

The others are unchanged from the archive
`sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20.tar.bz2`, which the makers of
sherpa-onnx [share on GitHub](https://github.com/k2-fsa/sherpa-onnx/releases/tag/kws-models).
Its SHA-256 is `68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6`.

## The voice of the user

`wespeaker_en_voxceleb_resnet34.onnx` is
[ResNet34 of WeSpeaker](https://github.com/wenet-e2e/wespeaker/blob/master/docs/pretrained.md),
unchanged from
[the models of sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models).

It was the best of five models in recordings of 56 people who speak Kannada
([OpenSLR 79](https://www.openslr.org/79)) and 40 who speak English
([OpenSLR 12](https://www.openslr.org/12)). Each of them taught it three sentences. "Missed" is
how often they were not known again, and "taken" how often each of the others was taken for
them, at a likeness of 0.40 for two seconds and more, 0.35 for one second:

| | Kannada: missed, taken | English: missed, taken |
|---|---|---|
| 1 second, quiet | 0 %, 10.8 % | 1 %, 1.1 % |
| 1 second, others talk behind it | 5 %, 6.5 % | 8 %, 0.9 % |
| 2 seconds, quiet | 0 %, 8.6 % | 0 %, 0.6 % |
| 2 seconds, others talk behind it | 0 %, 5.6 % | 2 %, 0.5 % |
| 3 seconds, others talk behind it | 1 %, 7.3 % | 1 %, 0.7 % |

Since version 0.16 the limits are a little higher: 0.41, 0.39 for less than 2.2 seconds, and
0.36 for less than 1.3. A likeness below 0.55 does not count either if the sound is much
quieter than the user was before. In ten minutes of another voice, 151 sentences, none was taken
for the user, and all ten sentences of the user were known. Those were two voices of Windows, so
it says less than the table.

"Behind it" is a tenth as strong. All of them were recorded in the same way. A television in a
room sounds more different.

## Licence

- **The model of WeSpeaker** is under the
  [Creative Commons Attribution 4.0 licence](https://creativecommons.org/licenses/by/4.0/), as
  VoxCeleb is, the recordings that it was trained with.
- **All other files** are under the
  [Apache License 2.0](../../../apps/desktop/scripts/licences/Apache-2.0.txt). The archive
  does not say so. The
  [author of the model](https://www.modelscope.cn/models/pkufool/icefall-kws-zipformer-zh-en-3M-2025-12-20)
  does, and a maintainer of sherpa-onnx
  [has confirmed it](https://github.com/k2-fsa/sherpa-onnx/issues/3802) for the whole
  folder. Nobody has said which recordings the model was trained with.
- **`en.phone`** is the
  [CMU Pronouncing Dictionary](https://github.com/cmusphinx/cmudict), with the first
  way to say each word. Its licence is in `en.phone.licence.txt`, and has to stay with
  every copy.

Both texts are in the app too, among the open-source licences.

## Left out

- the files with `chunk-8`: the same model, but it answers after 160 instead of 320
  milliseconds and hears less well
- `encoder-*.onnx` and `joiner-*.onnx` without `int8`, which are much larger
- `test_wavs`, a few recordings to try the model with

## Another version

1. Read its licence. Then bring `FILES` in `apps/desktop/scripts/licences.mjs` and this
   page up to date.
2. Put the files here, and their names and checksums into `crates/wake/src/files.rs`.
   The app refuses files that do not match.
3. See whether the sounds in `tokens.txt` are still those in `sounds.rs`, and whether the
   times in `clock.rs` are still right.
