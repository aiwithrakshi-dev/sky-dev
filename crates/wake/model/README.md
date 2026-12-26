# The model that hears the name

`sky-wake` listens for the name with these files. The installer brings the whole
folder along, as `wake`.

- `encoder-*.onnx`, `decoder-*.onnx` and `joiner-*.onnx` are the three parts of a
  small model that hears single sounds of English and Chinese.
- `tokens.txt` lists these sounds with their numbers.
- `en.phone` says how 126,052 English words sound.

They are unchanged from the archive
`sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20.tar.bz2`, which the makers of
sherpa-onnx [share on GitHub](https://github.com/k2-fsa/sherpa-onnx/releases/tag/kws-models).
Its SHA-256 is `68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6`.

## Licence

- **All files** are under the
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
