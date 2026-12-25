//! The speech models Sky-Dev offers. The size and the checksum of each file
//! are fixed here, so a file that is not exactly the expected one is never
//! used.

/// Where the files come from. The long number names one version of that
/// folder, and what is in a version does not change.
pub(crate) const SOURCE: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";

/// A speech model that runs on this computer.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// This is saved in the settings, so it must not change.
    pub id: &'static str,
    pub name: &'static str,
    /// What it is good for, in a few words for the user.
    pub about: &'static str,
    /// The size of the file.
    pub bytes: u64,
    pub(crate) file: &'static str,
    pub(crate) sha256: &'static str,
}

/// From the fastest to the most accurate. Each of them knows many languages.
pub static MODELS: [Model; 3] = [
    Model {
        id: "tiny",
        name: "Whisper tiny",
        about: "The fastest. Good for short commands.",
        bytes: 77_691_713,
        file: "ggml-tiny.bin",
        sha256: "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
    },
    Model {
        id: "base",
        name: "Whisper base",
        about: "Makes fewer mistakes and takes about twice as long.",
        bytes: 147_951_465,
        file: "ggml-base.bin",
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    Model {
        id: "small",
        name: "Whisper small",
        about: "The most accurate and the slowest. It uses about 1 GB of memory while it runs.",
        bytes: 487_601_967,
        file: "ggml-small.bin",
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_can_be_told_apart_and_checked() {
        for (index, model) in MODELS.iter().enumerate() {
            assert_eq!(model.sha256.len(), 64, "{}", model.id);
            assert!(
                model
                    .sha256
                    .chars()
                    .all(|digit| matches!(digit, '0'..='9' | 'a'..='f')),
                "{}",
                model.id
            );
            assert!(model.file.ends_with(".bin") && !model.file.contains(['/', '\\']));
            for other in &MODELS[index + 1..] {
                assert_ne!(model.id, other.id);
                assert_ne!(model.file, other.file);
                assert_ne!(model.sha256, other.sha256);
                assert!(model.bytes < other.bytes);
            }
        }
        assert!(SOURCE.starts_with("https://"));
    }
}
