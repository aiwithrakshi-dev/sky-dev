//! The files in the folder `model`. See the README there.

use std::{fs, path::Path};

use sha2::{Digest, Sha256};

use crate::WakeError;

pub(crate) const ENCODER: &str = "encoder-epoch-13-avg-2-chunk-16-left-64.int8.onnx";
pub(crate) const DECODER: &str = "decoder-epoch-13-avg-2-chunk-16-left-64.onnx";
pub(crate) const JOINER: &str = "joiner-epoch-13-avg-2-chunk-16-left-64.int8.onnx";
pub(crate) const TOKENS: &str = "tokens.txt";
/// Tells voices apart.
pub(crate) const SPEAKER: &str = "wespeaker_en_voxceleb_resnet34.onnx";
pub(crate) const DICTIONARY: &str = "en.phone";

/// The files with their SHA-256.
const CHECKSUMS: [(&str, &str); 6] = [
    (
        ENCODER,
        "408bbd740838c42d5bf6d1c5b80b3c88b616c7860b92d980328b5b068c76ae48",
    ),
    (
        DECODER,
        "63a22dd60f40fff082ac3e09afa507f6787da36df76ded2fbe145fa233e22c21",
    ),
    (
        JOINER,
        "190d4067b4cc20b72a42a1916e69d92052000fb7051a427ebb1bc72a69207dc1",
    ),
    (
        TOKENS,
        "2d3f32311f9b692b964da3c90e830258d3e78e013cb0c992dbfb15cd5a1a71b0",
    ),
    (
        DICTIONARY,
        "f7000ec3a90544c0c7c16090d8951779c2b322e14dad5006290f498567d439ea",
    ),
    (
        SPEAKER,
        "6928c40c3b5c695352998c261cb6f2250c4e52a991e324c0f63c2e10fe7c31f8",
    ),
];

/// Reads one of the files, and makes sure that it is the one that Sky-Dev came
/// with. sherpa-onnx ends the whole program over a file that is not.
pub(crate) fn read(folder: &Path, name: &str) -> Result<Vec<u8>, WakeError> {
    let bytes = fs::read(folder.join(name)).map_err(|error| {
        // Not the path, which has the name of the user in it.
        tracing::error!(file = name, reason = %error.kind(), "a file is missing");
        WakeError::Files
    })?;
    let checksum = hex(&Sha256::digest(&bytes));
    if CHECKSUMS.contains(&(name, checksum.as_str())) {
        Ok(bytes)
    } else {
        tracing::error!(file = name, "a file is not the one that Sky-Dev came with");
        Err(WakeError::Files)
    }
}

/// The way checksums are usually written.
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .map(|digit| char::from(DIGITS[usize::from(digit)]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::model;

    #[test]
    fn the_files_are_the_right_ones() {
        for (name, _) in CHECKSUMS {
            assert!(read(&model(), name).is_ok(), "{name}");
        }
        assert_eq!(read(&model(), "README.md"), Err(WakeError::Files));
        assert_eq!(read(&model(), "missing.onnx"), Err(WakeError::Files));
        assert_eq!(read(Path::new("nowhere"), ENCODER), Err(WakeError::Files));
    }

    #[test]
    fn checksums_are_written_in_the_usual_way() {
        assert_eq!(hex(&[0, 15, 16, 255]), "000f10ff");
        assert_eq!(hex(&[]), "");
    }
}
