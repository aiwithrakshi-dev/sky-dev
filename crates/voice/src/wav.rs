//! The WAV file format.

use crate::RATE;

const BYTES_PER_SAMPLE: u32 = 2;
const HEADER: usize = 44;

/// One channel of 16-bit samples at [`RATE`], as a WAV file.
pub fn encode(samples: &[i16]) -> Vec<u8> {
    // Thirty seconds of sound are a megabyte, so this fits easily.
    let sound = samples.len() as u32 * BYTES_PER_SAMPLE;
    let mut file = Vec::with_capacity(HEADER + sound as usize);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(HEADER as u32 - 8 + sound).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    // The size of what follows in this part, then "uncompressed", then the
    // number of channels.
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&RATE.to_le_bytes());
    file.extend_from_slice(&(RATE * BYTES_PER_SAMPLE).to_le_bytes());
    file.extend_from_slice(&(BYTES_PER_SAMPLE as u16).to_le_bytes());
    file.extend_from_slice(&(BYTES_PER_SAMPLE as u16 * 8).to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&sound.to_le_bytes());
    for sample in samples {
        file.extend_from_slice(&sample.to_le_bytes());
    }
    file
}

/// A sample from -1 to 1 the way files have it.
pub fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_says_what_is_in_it() {
        let file = encode(&[1, -2, 300]);
        assert_eq!(file.len(), 44 + 6);
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(file[4..8], 42_u32.to_le_bytes());
        assert_eq!(&file[8..16], b"WAVEfmt ");
        // One channel, 16,000 samples a second, two bytes each.
        assert_eq!(file[22..24], 1_u16.to_le_bytes());
        assert_eq!(file[24..28], 16_000_u32.to_le_bytes());
        assert_eq!(file[28..32], 32_000_u32.to_le_bytes());
        assert_eq!(file[34..36], 16_u16.to_le_bytes());
        assert_eq!(&file[36..40], b"data");
        assert_eq!(file[40..44], 6_u32.to_le_bytes());
        assert_eq!(file[44..], [1, 0, 0xFE, 0xFF, 0x2C, 0x01]);
    }

    #[test]
    fn silence_is_still_a_file() {
        assert_eq!(encode(&[]).len(), 44);
    }
}
