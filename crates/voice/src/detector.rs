//! Finds where speech starts and ends, by how loud the sound is.

use std::{collections::VecDeque, fmt, time::Duration};

use crate::{RATE, VoiceError, wav};

/// Sound is judged in pieces of 20 ms.
const FRAME: usize = RATE as usize / 50;
const PIECE: Duration = Duration::from_millis(20);
/// Kept from before the first loud piece, so a soft first sound is not cut
/// off.
const LEAD: usize = 15;
/// This many loud pieces in a row are a voice and not a click.
const TO_START: usize = 4;
/// Quiet for this long ends a request. People pause while they think.
const SENTENCE_GAP: usize = 45;
/// A command is a word or two, and has to be acted on quickly.
const WORD_GAP: usize = 20;
/// Quiet that is kept at the end.
const TAIL: usize = 10;
/// Less loud sound than this is a cough or a door.
const LEAST_SPEECH: usize = 8;
/// Thirty seconds. Requests for speech-to-text have a size limit.
const LONGEST: usize = 50 * 30;
/// Quieter than this is never speech, however quiet the room is.
const QUIETEST_SPEECH: f32 = 0.005;
/// Speech is at least this many times louder than the room.
const ABOVE_ROOM: f32 = 3.0;
/// The room is measured again within a moment once it gets quieter, ...
const ROOM_FALLS: f32 = 0.2;
/// ...in a few seconds once it gets louder, ...
const ROOM_RISES: f32 = 0.01;
/// ...and slowly while someone seems to speak, so that music or a fan stops
/// counting as speech after a while.
const ROOM_RISES_IN_SPEECH: f32 = 0.001;
/// The loudness is reported every 60 ms.
const LEVEL_EVERY: usize = 3;
/// This far below full loudness shows as nothing.
const LEVEL_RANGE_DB: f32 = 80.0;

/// How soon quiet means that someone has finished.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pace {
    /// A request, with pauses to think.
    #[default]
    Sentence,
    /// A short command, such as "stop".
    Word,
}

/// What the microphone noticed.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// How loud it is, from 0 to 1. Comes about sixteen times a second. Only
    /// complete silence is 0.
    Level(f32),
    /// Someone started to speak. `Spoke` or `Dropped` follows, or this once
    /// more if the talk key made it begin anew.
    Started,
    Spoke(Utterance),
    /// It was too short to be speech.
    Dropped,
    /// The microphone stopped working. Nothing comes after this.
    Failed(VoiceError),
}

/// Something that was said: one channel at [`RATE`].
#[derive(Clone, PartialEq, Eq)]
pub struct Utterance {
    samples: Vec<i16>,
    held: bool,
    /// How long it had been quiet when this was reported.
    pause: Duration,
}

impl Utterance {
    #[must_use]
    pub fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.samples.len() as f64 / f64::from(RATE))
    }

    /// Whether the talk key was down, which means it was said to Sky-Dev.
    #[must_use]
    pub fn was_held(&self) -> bool {
        self.held
    }

    /// The quiet that showed that the speaker had finished. The last sound
    /// was this long before the utterance was reported.
    #[must_use]
    pub fn pause(&self) -> Duration {
        self.pause
    }

    /// The sound as a WAV file.
    #[must_use]
    pub fn wav(&self) -> Vec<u8> {
        wav::encode(&self.samples)
    }
}

/// What someone said does not belong in a log.
impl fmt::Debug for Utterance {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Utterance")
            .field("duration", &self.duration())
            .field("held", &self.held)
            .finish()
    }
}

/// Takes sound and tells where the speech in it is.
pub struct Detector {
    pace: Pace,
    /// Sound that does not fill a piece yet.
    partial: Vec<f32>,
    /// The latest sound while nobody speaks.
    lead: VecDeque<i16>,
    /// How loud the room is without speech.
    room: f32,
    state: State,
    /// The loudest piece since the last report, and how many pieces ago that
    /// report was.
    loudest: f32,
    since_report: usize,
}

enum State {
    /// With the number of loud pieces in a row.
    Waiting(usize),
    Speaking(Speech),
}

struct Speech {
    sound: Vec<i16>,
    /// Pieces that were loud.
    loud: usize,
    /// Quiet pieces since the last loud one.
    quiet: usize,
    /// The talk key is down, so only letting go ends it.
    held: bool,
}

impl Default for Detector {
    fn default() -> Self {
        Self {
            pace: Pace::default(),
            partial: Vec::with_capacity(FRAME),
            lead: VecDeque::with_capacity(LEAD * FRAME),
            room: QUIETEST_SPEECH / ABOVE_ROOM,
            state: State::Waiting(0),
            loudest: 0.0,
            since_report: 0,
        }
    }
}

impl Detector {
    pub fn set_pace(&mut self, pace: Pace) {
        self.pace = pace;
    }

    /// Takes sound at [`RATE`], in pieces of any size.
    pub fn hear(&mut self, mut sound: &[f32], tell: &mut dyn FnMut(Heard)) {
        while !sound.is_empty() {
            let (now, later) = sound.split_at((FRAME - self.partial.len()).min(sound.len()));
            self.partial.extend_from_slice(now);
            sound = later;
            if self.partial.len() == FRAME {
                let mut piece = std::mem::take(&mut self.partial);
                self.piece(&piece, tell);
                piece.clear();
                self.partial = piece;
            }
        }
    }

    /// The talk key went down: whatever comes now was said to Sky-Dev. So was
    /// what someone is saying already, unless it is to begin `anew`: then
    /// nothing from before the key counts.
    pub fn hold(&mut self, anew: bool, tell: &mut dyn FnMut(Heard)) {
        if anew {
            self.partial.clear();
            self.lead.clear();
        } else if let State::Speaking(speech) = &mut self.state {
            speech.held = true;
            return;
        }
        self.begin(true, 0, tell);
    }

    /// The talk key came up.
    pub fn release(&mut self, tell: &mut dyn FnMut(Heard)) {
        if matches!(&self.state, State::Speaking(speech) if speech.held) {
            self.finish(tell);
        }
    }

    fn piece(&mut self, piece: &[f32], tell: &mut dyn FnMut(Heard)) {
        let loudness = loudness(piece);
        self.loudest = self.loudest.max(loudness);
        self.since_report += 1;
        if self.since_report == LEVEL_EVERY {
            tell(Heard::Level(level(self.loudest)));
            self.loudest = 0.0;
            self.since_report = 0;
        }

        let is_loud = loudness > (self.room * ABOVE_ROOM).max(QUIETEST_SPEECH);
        let pull = if loudness < self.room {
            ROOM_FALLS
        } else if matches!(self.state, State::Speaking(_)) {
            ROOM_RISES_IN_SPEECH
        } else {
            ROOM_RISES
        };
        self.room += (loudness - self.room) * pull;

        let samples = piece.iter().map(|sample| to_i16(*sample));
        let gap = match self.pace {
            Pace::Sentence => SENTENCE_GAP,
            Pace::Word => WORD_GAP,
        };
        let (begins, ends) = match &mut self.state {
            State::Waiting(in_a_row) => {
                self.lead.extend(samples);
                let too_old = self.lead.len().saturating_sub(LEAD * FRAME);
                self.lead.drain(..too_old);
                *in_a_row = if is_loud { *in_a_row + 1 } else { 0 };
                (*in_a_row >= TO_START, false)
            }
            State::Speaking(speech) => {
                speech.sound.extend(samples);
                if is_loud {
                    speech.loud += 1;
                    speech.quiet = 0;
                } else {
                    speech.quiet += 1;
                }
                let full = speech.sound.len() >= LONGEST * FRAME;
                (false, full || (!speech.held && speech.quiet >= gap))
            }
        };
        if begins {
            self.begin(false, TO_START, tell);
        }
        if ends {
            self.finish(tell);
        }
    }

    fn begin(&mut self, held: bool, loud: usize, tell: &mut dyn FnMut(Heard)) {
        self.state = State::Speaking(Speech {
            sound: self.lead.drain(..).collect(),
            loud,
            quiet: 0,
            held,
        });
        tell(Heard::Started);
    }

    fn finish(&mut self, tell: &mut dyn FnMut(Heard)) {
        let State::Speaking(speech) = std::mem::replace(&mut self.state, State::Waiting(0)) else {
            return;
        };
        if speech.loud < LEAST_SPEECH {
            tell(Heard::Dropped);
            return;
        }
        let mut samples = speech.sound;
        let spare = speech.quiet.saturating_sub(TAIL) * FRAME;
        samples.truncate(samples.len().saturating_sub(spare));
        tell(Heard::Spoke(Utterance {
            samples,
            held: speech.held,
            pause: PIECE * u32::try_from(speech.quiet).unwrap_or(u32::MAX),
        }));
    }
}

/// The root of the mean square, which is how loud a piece sounds.
fn loudness(piece: &[f32]) -> f32 {
    let squares: f32 = piece.iter().map(|sample| sample * sample).sum();
    (squares / piece.len().max(1) as f32).sqrt()
}

/// Loudness the way ears judge it, from 0 to 1.
fn level(loudness: f32) -> f32 {
    if loudness <= 0.0 {
        return 0.0;
    }
    let decibels = 20.0 * loudness.log10();
    ((decibels + LEVEL_RANGE_DB) / LEVEL_RANGE_DB).clamp(0.0, 1.0)
}

fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOUD: f32 = 0.3;

    /// A steady tone, which the detector cannot tell from a voice.
    fn tone(milliseconds: usize, loudness: f32) -> Vec<f32> {
        (0..RATE as usize * milliseconds / 1000)
            .map(|index| {
                (index as f32 * 220.0 * std::f32::consts::TAU / RATE as f32).sin() * loudness
            })
            .collect()
    }

    /// A room with a little hiss in it.
    fn quiet(milliseconds: usize) -> Vec<f32> {
        tone(milliseconds, 0.0005)
    }

    /// Everything but the loudness reports.
    fn hear(detector: &mut Detector, sound: &[Vec<f32>]) -> Vec<Heard> {
        let mut heard = Vec::new();
        for part in sound {
            // In pieces of an odd size, as a microphone delivers them.
            for piece in part.chunks(441) {
                detector.hear(piece, &mut |event| heard.push(event));
            }
        }
        heard.retain(|event| !matches!(event, Heard::Level(_)));
        heard
    }

    fn milliseconds(heard: &Heard) -> u128 {
        match heard {
            Heard::Spoke(utterance) => utterance.duration().as_millis(),
            other => panic!("expected speech, not {other:?}"),
        }
    }

    #[test]
    fn a_request_is_found_with_a_little_quiet_around_it() {
        let mut detector = Detector::default();
        let heard = hear(&mut detector, &[quiet(1000), tone(1000, LOUD), quiet(2000)]);
        assert_eq!(heard.len(), 2, "{heard:?}");
        assert_eq!(heard[0], Heard::Started);
        // A second of speech, 300 ms before it and 200 ms after it.
        let length = milliseconds(&heard[1]);
        assert!((1400..=1560).contains(&length), "{length} ms");
        let Heard::Spoke(utterance) = &heard[1] else {
            unreachable!()
        };
        assert!(!utterance.was_held());
        // It was reported once it had been quiet for long enough.
        assert_eq!(utterance.pause(), Duration::from_millis(900));
        assert_eq!(utterance.wav().len(), 44 + utterance.samples.len() * 2);
    }

    #[test]
    fn a_click_is_not_speech() {
        let mut detector = Detector::default();
        // Too short to start anything.
        let heard = hear(&mut detector, &[quiet(500), tone(60, LOUD), quiet(1500)]);
        assert!(heard.is_empty(), "{heard:?}");
        // Long enough to listen up, too short to be a word.
        assert_eq!(
            hear(&mut detector, &[tone(120, LOUD), quiet(1500)]),
            [Heard::Started, Heard::Dropped]
        );
    }

    #[test]
    fn a_pause_to_think_does_not_end_a_request() {
        let mut detector = Detector::default();
        let sound = [
            quiet(500),
            tone(500, LOUD),
            quiet(600),
            tone(500, LOUD),
            quiet(1500),
        ];
        let heard = hear(&mut detector, &sound);
        assert_eq!(heard.len(), 2, "{heard:?}");
        let length = milliseconds(&heard[1]);
        assert!((2000..=2200).contains(&length), "{length} ms");
    }

    #[test]
    fn a_command_ends_sooner_than_a_request() {
        let sound = [quiet(500), tone(400, LOUD), quiet(600)];
        let mut detector = Detector::default();
        assert_eq!(hear(&mut detector, &sound), [Heard::Started]);

        let mut detector = Detector::default();
        detector.set_pace(Pace::Word);
        let heard = hear(&mut detector, &sound);
        assert_eq!(heard.len(), 2, "{heard:?}");
        let Heard::Spoke(utterance) = &heard[1] else {
            panic!("{heard:?}")
        };
        assert_eq!(utterance.pause(), Duration::from_millis(400));
    }

    #[test]
    fn the_talk_key_decides_where_speech_ends() {
        let mut detector = Detector::default();
        let mut heard = hear(&mut detector, &[quiet(500)]);
        assert!(heard.is_empty(), "{heard:?}");
        detector.hold(false, &mut |event| heard.push(event));
        // The pause would end a request that nobody holds the key for.
        heard.extend(hear(
            &mut detector,
            &[tone(300, LOUD), quiet(1500), tone(300, LOUD), quiet(100)],
        ));
        assert_eq!(heard, [Heard::Started]);
        detector.release(&mut |event| heard.push(event));

        assert_eq!(heard.len(), 2, "{heard:?}");
        let Heard::Spoke(utterance) = &heard[1] else {
            panic!("{heard:?}")
        };
        assert!(utterance.was_held());
        // The key came up a moment after the last word.
        assert_eq!(utterance.pause(), Duration::from_millis(100));
        // Everything since the key went down, and 300 ms before it.
        let length = utterance.duration().as_millis();
        assert!((2450..=2550).contains(&length), "{length} ms");

        // Letting go again does nothing.
        detector.release(&mut |event| heard.push(event));
        assert_eq!(heard.len(), 2);
    }

    #[test]
    fn holding_the_key_without_a_word_is_dropped() {
        let mut detector = Detector::default();
        let mut heard = Vec::new();
        detector.hold(false, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[quiet(1000)]));
        detector.release(&mut |event| heard.push(event));
        assert_eq!(heard, [Heard::Started, Heard::Dropped]);
    }

    #[test]
    fn the_key_takes_over_speech_that_has_started() {
        let mut detector = Detector::default();
        let mut heard = hear(&mut detector, &[quiet(500), tone(300, LOUD)]);
        detector.hold(false, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[quiet(1500)]));
        assert_eq!(heard, [Heard::Started]);
        detector.release(&mut |event| heard.push(event));
        assert!(matches!(&heard[1], Heard::Spoke(utterance) if utterance.was_held()));
    }

    #[test]
    fn nothing_from_before_the_key_counts_if_it_begins_anew() {
        let mut detector = Detector::default();
        // Sky-Dev reads something out for three seconds, and hears itself.
        let mut heard = hear(&mut detector, &[quiet(500), tone(3000, LOUD)]);
        detector.hold(true, &mut |event| heard.push(event));
        heard.extend(hear(
            &mut detector,
            &[quiet(300), tone(500, LOUD), quiet(100)],
        ));
        detector.release(&mut |event| heard.push(event));
        let [Heard::Started, Heard::Started, said] = heard.as_slice() else {
            panic!("{heard:?}")
        };
        assert!(matches!(said, Heard::Spoke(utterance) if utterance.was_held()));
        // From the key going down to it coming up, and no more.
        let length = milliseconds(said);
        assert!((850..=950).contains(&length), "{length} ms");
    }

    #[test]
    fn speech_without_end_is_cut_after_thirty_seconds() {
        let mut detector = Detector::default();
        // Louder and softer in turn, as speech is, so it never becomes the
        // room.
        let sound: Vec<Vec<f32>> = (0..90)
            .flat_map(|_| [tone(300, LOUD), quiet(100)])
            .collect();
        let heard = hear(&mut detector, &sound);
        assert_eq!(heard[0], Heard::Started);
        assert_eq!(milliseconds(&heard[1]), 30_000);
    }

    #[test]
    fn a_steady_noise_becomes_the_room() {
        let mut detector = Detector::default();
        // A fan starts. It is taken for speech once, for a few seconds.
        let heard = hear(&mut detector, &[quiet(500), tone(60_000, 0.05)]);
        assert_eq!(heard.len(), 2, "{heard:?}");
        let length = milliseconds(&heard[1]);
        assert!((5000..=12_000).contains(&length), "{length} ms");

        // Someone who speaks up over it is still heard.
        let heard = hear(&mut detector, &[tone(800, 0.4), tone(1500, 0.05)]);
        assert_eq!(heard.len(), 2, "{heard:?}");
        assert!(matches!(heard[1], Heard::Spoke(_)));
    }

    #[test]
    fn loudness_is_reported_between_nothing_and_everything() {
        let mut levels = Vec::new();
        let mut detector = Detector::default();
        let mut keep = |event: Heard| {
            if let Heard::Level(level) = event {
                levels.push(level);
            }
        };
        detector.hear(&[0.0; 1600], &mut keep);
        detector.hear(&quiet(100), &mut keep);
        detector.hear(&tone(100, LOUD), &mut keep);
        detector.hear(&tone(100, 1.0), &mut keep);
        // One report for every 60 ms.
        assert_eq!(levels.len(), 6, "{levels:?}");
        assert_eq!(levels[0], 0.0);
        assert!(levels[2] > 0.0 && levels[2] < 0.3, "{levels:?}");
        assert!(levels[4] > 0.7 && levels[4] < 1.0, "{levels:?}");
        assert!(levels[5] > 0.95, "{levels:?}");
    }
}
