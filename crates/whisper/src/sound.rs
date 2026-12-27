//! Takes the sound out of a WAV file.

/// What the models were made for.
const RATE: u32 = 16_000;

/// The samples in a WAV file, each from -1 to 1. `None` unless it is one
/// channel of 16-bit samples at 16 kHz, which is what sky-voice records and
/// all the models take.
pub(crate) fn samples(wav: &[u8]) -> Option<Vec<f32>> {
    // The four bytes in between say how long the file is.
    let mut rest = wav.strip_prefix(b"RIFF")?.get(4..)?.strip_prefix(b"WAVE")?;
    let mut fits = false;
    loop {
        let (name, after) = rest.split_first_chunk::<4>()?;
        let (size, after) = after.split_first_chunk::<4>()?;
        let size = u32::from_le_bytes(*size) as usize;
        match name {
            b"fmt " => fits = is_right_kind(after.get(..size)?)?,
            b"data" => {
                return fits.then(|| {
                    // A recording that was cut off is still worth hearing.
                    let (pairs, _) = after[..size.min(after.len())].as_chunks::<2>();
                    pairs
                        .iter()
                        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32_768.0)
                        .collect()
                });
            }
            _ => {}
        }
        // Every part begins at an even place.
        rest = after.get(size.checked_add(size % 2)?..)?;
    }
}

/// `None` if the description is too short to be one.
fn is_right_kind(format: &[u8]) -> Option<bool> {
    let number = |at: usize| {
        let bytes = format.get(at..)?.first_chunk::<2>()?;
        Some(u16::from_le_bytes(*bytes))
    };
    let rate = u32::from_le_bytes(*format.get(4..)?.first_chunk::<4>()?);
    let (uncompressed, channels, bits) = (number(0)? == 1, number(2)?, number(14)?);
    Some(uncompressed && channels == 1 && rate == RATE && bits == 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut part = name.to_vec();
        part.extend((content.len() as u32).to_le_bytes());
        part.extend(content);
        if content.len() % 2 == 1 {
            part.push(0);
        }
        part
    }

    fn format(kind: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let mut format = Vec::new();
        format.extend(kind.to_le_bytes());
        format.extend(channels.to_le_bytes());
        format.extend(rate.to_le_bytes());
        // Bytes a second and bytes a sample, which follow from the others.
        format.extend([0; 6]);
        format.extend(bits.to_le_bytes());
        part(b"fmt ", &format)
    }

    fn file(parts: &[Vec<u8>]) -> Vec<u8> {
        let parts = parts.concat();
        let mut file = b"RIFF".to_vec();
        file.extend((parts.len() as u32 + 4).to_le_bytes());
        file.extend(b"WAVE");
        file.extend(parts);
        file
    }

    fn sound(samples: &[i16]) -> Vec<u8> {
        let bytes: Vec<u8> = samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        part(b"data", &bytes)
    }

    #[test]
    fn samples_become_numbers_around_zero() {
        let wav = file(&[format(1, 1, 16_000, 16), sound(&[0, 16_384, -32_768])]);
        assert_eq!(samples(&wav), Some(vec![0.0, 0.5, -1.0]));
    }

    #[test]
    fn other_parts_are_skipped() {
        let wav = file(&[
            part(b"LIST", b"odd"),
            format(1, 1, 16_000, 16),
            part(b"fact", &[1, 2, 3, 4]),
            sound(&[16_384]),
        ]);
        assert_eq!(samples(&wav), Some(vec![0.5]));
    }

    #[test]
    fn a_recording_that_was_cut_off_is_used_as_far_as_it_goes() {
        let mut wav = file(&[format(1, 1, 16_000, 16), sound(&[16_384, 16_384])]);
        wav.truncate(wav.len() - 1);
        assert_eq!(samples(&wav), Some(vec![0.5]));
    }

    #[test]
    fn any_other_kind_of_file_is_refused() {
        let right = format(1, 1, 16_000, 16);
        let wrong = [
            file(&[format(3, 1, 16_000, 16), sound(&[1])]),
            file(&[format(1, 2, 16_000, 16), sound(&[1])]),
            file(&[format(1, 1, 44_100, 16), sound(&[1])]),
            file(&[format(1, 1, 16_000, 8), sound(&[1])]),
            // The sound comes before anything says what kind it is.
            file(&[sound(&[1]), right.clone()]),
            file(&[right]),
            file(&[]),
            b"RIFF".to_vec(),
            b"not a sound".to_vec(),
            Vec::new(),
        ];
        for (index, wav) in wrong.iter().enumerate() {
            assert_eq!(samples(wav), None, "file {index}");
        }
    }
}
