//! Finds where speech starts and ends, and hears certain words in it.

use std::{collections::VecDeque, fmt, mem, ops::Range, time::Duration};

use crate::{
    RATE, VoiceError,
    ear::{Ear, Voices},
    wav,
};

/// Sound is judged in pieces of 20 ms.
const FRAME: usize = RATE as usize / 50;
const PIECE: Duration = Duration::from_millis(20);
/// Kept from before the first loud piece, so a soft first sound is not cut
/// off.
const LEAD: usize = 15;
/// The same for a spotter. It knows words better with a second of what came
/// before them.
const SPOTTER_LEAD: usize = 50;
/// This many loud pieces in a row are a voice and not a click.
const TO_START: usize = 4;
/// Quiet for this long ends a request. People pause while they think.
const SENTENCE_GAP: usize = 32;
/// A command is a word or two, and has to be acted on quickly.
const WORD_GAP: usize = 20;
/// Quiet that is kept at the end.
const TAIL: usize = 10;
/// Less loud sound than this is a cough or a door.
const LEAST_SPEECH: usize = 8;
/// Thirty seconds. Requests for speech-to-text have a size limit.
const LONGEST: usize = 50 * 30;
/// While only a spotter listens, nobody may ever pause, on television for
/// example. Twenty seconds of it are kept, in case it turns out to be meant for
/// Sky-Dev.
const MOST_KEPT: usize = 50 * 20;
/// Quieter than this is never speech, however quiet the room is.
const QUIETEST_SPEECH: f32 = 0.005;
/// Speech is at least this many times louder than the room.
const ABOVE_ROOM: f32 = 2.0;
/// The same for its name. With a fan or music beside them, a voice is hardly louder than
/// the room, and the spotter still finds the name. It costs little to let it try.
const NAME_ABOVE_ROOM: f32 = 1.3;
/// The room is measured again within a moment once it gets quieter, ...
const ROOM_FALLS: f32 = 0.2;
/// ...in a few seconds once it gets louder, ...
const ROOM_RISES: f32 = 0.01;
/// ...and slowly while someone seems to speak, so that voices in the
/// background stop counting as speech after a while.
const ROOM_RISES_IN_SPEECH: f32 = 0.001;
/// The loudness is reported every 60 ms.
const LEVEL_EVERY: usize = 3;
/// Nobody takes longer than 1.5 seconds to say a name.
const LONGEST_WORD: usize = 75;
/// Counted back from the end of a name, these pieces came before it: 1.3 to 2.1 seconds.
const BEFORE_A_WORD: Range<usize> = 65..105;
/// A breath or a click in them is no speech yet.
const MOST_BEFORE_A_WORD: usize = 8;
/// What somebody is saying is handed on every 200 ms.
const HAND_ON_EVERY: usize = 10;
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

/// What becomes of something that someone is saying when the talk key goes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Earlier {
    /// It belongs to what is said with the key.
    Counts,
    /// It was said to somebody else, so it is heard as it would be without the key. There may
    /// be a "stop" in it.
    IsApart,
    /// It was Sky-Dev itself, or nobody was to listen then.
    IsLeftOut,
}

/// What the microphone cares about. The talk key works with each of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Attention {
    /// Everything that is said.
    #[default]
    All,
    /// Asleep: only the words of the first spotter. Nothing else is reported,
    /// not even the loudness.
    Name,
    /// While Sky-Dev speaks: only the words of the second spotter.
    Over,
}

/// Hears certain words in sound as it arrives. `sky-wake` has one.
pub trait Spotter: Send {
    /// Takes sound at [`RATE`]. Says which of its words has just ended, and how
    /// many samples at the end of everything it was given so far came after
    /// that word.
    fn hear(&mut self, sound: &[f32]) -> Option<Spotted>;
    /// Forgets what it has heard.
    fn reset(&mut self);
}

/// A word that a [`Spotter`] knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spotted {
    /// Its place in the list of words.
    pub word: usize,
    /// How many samples came after it.
    pub since: usize,
}

/// Who listens while not everything that is said matters.
#[derive(Default)]
pub struct Spotters {
    /// For [`Attention::Name`].
    pub name: Option<Box<dyn Spotter>>,
    /// For [`Attention::Over`].
    pub over: Option<Box<dyn Spotter>>,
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
    /// The next piece of what they are saying, at [`RATE`]. Together, the pieces are the
    /// beginning of what `Spoke` has in the end, or a little more.
    Goes(Utterance),
    Spoke(Utterance),
    /// It was too short to be speech, or it stopped mattering because the
    /// microphone was told to care about certain words only.
    Dropped,
    /// How the one sounds who has just said the word that is reported next, and whether it was
    /// quiet before it. Whoever calls somebody begins with the name. In the middle of a
    /// sentence, other words sound like it by chance.
    By {
        sound: Utterance,
        after_quiet: bool,
    },
    /// One of the spotter's words, by its place in the list. The microphone
    /// cares about everything from here on. What was said before the word and
    /// the word itself are dropped. What follows in the same breath is reported
    /// as usual: `Started`, then `Spoke` or `Dropped`.
    Called(usize),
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
    /// How much of it was a voice.
    voiced: Duration,
}

/// Less of a voice than this is a cough or a chair, and no word.
const CLEAR: Duration = Duration::from_millis(200);
/// In speech, at least one part of so many is a voice.
const CLEAR_PART: u32 = 5;

impl Utterance {
    /// What somebody has said so far, of which so much was a voice.
    #[must_use]
    pub const fn so_far(samples: Vec<i16>, held: bool, voiced: Duration) -> Self {
        Self {
            samples,
            held,
            pause: Duration::ZERO,
            voiced,
        }
    }

    #[must_use]
    pub const fn voiced(&self) -> Duration {
        self.voiced
    }

    /// Whether there is clearly speech in it. Anything else is not worth sending to anybody,
    /// and speech models make up words for it.
    #[must_use]
    pub fn is_clear(&self) -> bool {
        self.voiced >= CLEAR && self.voiced * CLEAR_PART >= self.duration()
    }

    /// One channel at [`RATE`].
    #[must_use]
    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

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

    /// The sound itself, from -1 to 1.
    #[must_use]
    pub fn sound(&self) -> Vec<f32> {
        let samples = self.samples.iter();
        samples.map(|sample| f32::from(*sample) / 32768.0).collect()
    }

    /// How loud the loud parts of it are, from 0 to 1. Whoever is near the microphone is
    /// louder than a television at the other end of the room.
    #[must_use]
    pub fn loudness(&self) -> f32 {
        let sound = self.sound();
        let mut pieces: Vec<f32> = sound.chunks(FRAME).map(loudness).collect();
        pieces.sort_by(f32::total_cmp);
        // The quiet between the words does not count, and neither does a single knock.
        pieces.get(pieces.len() * 4 / 5).copied().unwrap_or(0.0)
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
    attention: Attention,
    spotters: Spotters,
    ear: Box<dyn Ear>,
    /// Sound that does not fill a piece yet.
    partial: Vec<f32>,
    /// The latest sound while nobody speaks.
    lead: Pieces,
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
    pieces: Pieces,
    /// Pieces at the beginning that only a spotter needs.
    spare: usize,
    /// Quiet pieces since the last loud one.
    quiet: usize,
    /// The talk key is down, so only letting go ends it.
    held: bool,
    /// It had begun before the talk key went down.
    is_older: bool,
    /// Whether [`Heard::Started`] was told. If not, only a spotter listens.
    told: bool,
    /// How many pieces were handed on.
    handed: usize,
}

impl Speech {
    /// From here on this is something that someone says to Sky-Dev.
    fn begins(&mut self, tell: &mut dyn FnMut(Heard)) {
        self.pieces.keep(self.pieces.count() - self.spare);
        self.spare = 0;
        self.told = true;
        self.handed = 0;
        tell(Heard::Started);
    }

    /// Hands on what has come since the last time, if it is enough.
    fn hands_on(&mut self, tell: &mut dyn FnMut(Heard)) {
        let new = self.pieces.count() - self.handed;
        if new >= HAND_ON_EVERY {
            self.handed = self.pieces.count();
            let latest = self.pieces.loud.iter().rev().take(new);
            let voiced = long(latest.filter(|is_loud| **is_loud).count());
            let sound = self.pieces.last(new);
            let samples = sound.iter().copied().map(wav::to_i16).collect();
            tell(Heard::Goes(Utterance::so_far(samples, self.held, voiced)));
        }
    }
}

/// Whole pieces of sound, and for each whether it counts as speech.
#[derive(Default)]
struct Pieces {
    sound: VecDeque<f32>,
    loud: VecDeque<bool>,
}

impl Pieces {
    fn push(&mut self, piece: &[f32], is_loud: bool) {
        self.sound.extend(piece);
        self.loud.push_back(is_loud);
    }

    fn count(&self) -> usize {
        self.loud.len()
    }

    /// Drops the oldest until no more than `most` are left. Returns how many
    /// went.
    fn keep(&mut self, most: usize) -> usize {
        let too_old = self.count().saturating_sub(most);
        self.sound.drain(..too_old * FRAME);
        self.loud.drain(..too_old);
        too_old
    }

    /// The sound of the last pieces, `most` of them or all there are.
    fn last(&mut self, most: usize) -> &[f32] {
        let first = self.count().saturating_sub(most) * FRAME;
        &self.sound.make_contiguous()[first..]
    }

    fn clear(&mut self) {
        self.sound.clear();
        self.loud.clear();
    }
}

impl Default for Detector {
    fn default() -> Self {
        Self::new(Spotters::default())
    }
}

impl Detector {
    /// Cares about everything until [`attend`](Self::attend) says otherwise.
    #[must_use]
    pub fn new(spotters: Spotters) -> Self {
        Self::with_ear(spotters, Box::<Voices>::default())
    }

    fn with_ear(spotters: Spotters, ear: Box<dyn Ear>) -> Self {
        Self {
            pace: Pace::default(),
            attention: Attention::default(),
            spotters,
            ear,
            partial: Vec::with_capacity(FRAME),
            lead: Pieces::default(),
            room: QUIETEST_SPEECH / ABOVE_ROOM,
            state: State::Waiting(0),
            loudest: 0.0,
            since_report: 0,
        }
    }

    pub fn set_pace(&mut self, pace: Pace) {
        self.pace = pace;
    }

    /// Changes what matters. If someone is speaking and now everything does,
    /// they have started, and nothing of what they said so far is lost. `anew`
    /// leaves out what was heard before this.
    pub fn attend(&mut self, attention: Attention, anew: bool, tell: &mut dyn FnMut(Heard)) {
        if attention == self.attention {
            return;
        }
        self.care_about(attention);
        if anew && !self.is_held() {
            self.partial.clear();
            self.lead.clear();
            let before = mem::replace(&mut self.state, State::Waiting(0));
            if matches!(before, State::Speaking(speech) if speech.told) {
                tell(Heard::Dropped);
            }
            return;
        }
        match &mut self.state {
            // What is said with the talk key down is for Sky-Dev anyway.
            State::Speaking(speech) if !speech.held => {
                if attention == Attention::All {
                    speech.begins(tell);
                    return;
                }
                if mem::take(&mut speech.told) {
                    tell(Heard::Dropped);
                }
                self.spot_from_before(tell);
            }
            _ => {}
        }
    }

    /// Takes sound at [`RATE`], in pieces of any size.
    pub fn hear(&mut self, mut sound: &[f32], tell: &mut dyn FnMut(Heard)) {
        while !sound.is_empty() {
            let missing = FRAME - self.partial.len();
            let (now, later) = sound.split_at(missing.min(sound.len()));
            self.partial.extend_from_slice(now);
            sound = later;
            if self.partial.len() == FRAME {
                let mut piece = mem::take(&mut self.partial);
                self.piece(&piece, tell);
                piece.clear();
                self.partial = piece;
            }
        }
    }

    /// The talk key went down: whatever comes now was said to Sky-Dev. `earlier` says what
    /// becomes of what someone is saying already.
    pub fn hold(&mut self, earlier: Earlier, tell: &mut dyn FnMut(Heard)) {
        if let (Earlier::Counts, State::Speaking(speech)) = (earlier, &mut self.state) {
            speech.held = true;
            speech.is_older = true;
            if !speech.told {
                speech.begins(tell);
            }
            return;
        }
        if earlier == Earlier::IsApart {
            self.finish(tell);
        }
        if earlier != Earlier::Counts {
            self.partial.clear();
            self.lead.clear();
        }
        self.begin(true, tell);
    }

    /// The talk key came up. `counts` is false if it was down for so short a time that
    /// nobody can have said anything with it. What had begun before goes on then, as if
    /// nobody had touched the key.
    pub fn release(&mut self, counts: bool, tell: &mut dyn FnMut(Heard)) {
        match &mut self.state {
            State::Speaking(speech) if !counts && speech.held && speech.is_older => {
                speech.held = false;
            }
            State::Speaking(speech) if speech.held => {
                if counts {
                    self.finish(tell);
                } else {
                    self.state = State::Waiting(0);
                    tell(Heard::Dropped);
                }
            }
            _ => {}
        }
    }

    fn is_held(&self) -> bool {
        matches!(&self.state, State::Speaking(speech) if speech.held)
    }

    fn care_about(&mut self, attention: Attention) {
        self.attention = attention;
        self.loudest = 0.0;
        self.since_report = 0;
    }

    fn piece(&mut self, piece: &[f32], tell: &mut dyn FnMut(Heard)) {
        let loudness = loudness(piece);
        if self.attention == Attention::All || self.is_held() {
            self.loudest = self.loudest.max(loudness);
            self.since_report += 1;
            if self.since_report == LEVEL_EVERY {
                tell(Heard::Level(level(self.loudest)));
                self.loudest = 0.0;
                self.since_report = 0;
            }
        }
        let is_speech = self.is_speech(piece, loudness);
        self.follow(piece, is_speech, tell);
    }

    /// Whether a piece is loud enough to be meant for Sky-Dev, and a voice.
    fn is_speech(&mut self, piece: &[f32], loudness: f32) -> bool {
        // The ear learns from everything it hears, so it is always asked.
        let is_voice = self.ear.is_voice(piece) || self.is_held();
        let above = if self.attention == Attention::Name {
            NAME_ABOVE_ROOM
        } else {
            ABOVE_ROOM
        };
        let is_loud = loudness > (self.room * above).max(QUIETEST_SPEECH);
        let pull = if loudness < self.room {
            ROOM_FALLS
        } else if matches!(self.state, State::Speaking(_)) {
            ROOM_RISES_IN_SPEECH
        } else {
            ROOM_RISES
        };
        self.room += (loudness - self.room) * pull;
        is_loud && is_voice
    }

    fn follow(&mut self, piece: &[f32], is_speech: bool, tell: &mut dyn FnMut(Heard)) {
        match &mut self.state {
            State::Waiting(in_a_row) => {
                self.lead.push(piece, is_speech);
                self.lead.keep(match self.attention {
                    Attention::All => LEAD,
                    Attention::Name | Attention::Over => SPOTTER_LEAD,
                });
                *in_a_row = if is_speech { *in_a_row + 1 } else { 0 };
                if *in_a_row >= TO_START {
                    self.begin(false, tell);
                }
            }
            State::Speaking(speech) => {
                speech.pieces.push(piece, is_speech);
                speech.quiet = if is_speech { 0 } else { speech.quiet + 1 };
                let gap = match self.pace {
                    Pace::Word if speech.told => WORD_GAP,
                    _ => SENTENCE_GAP,
                };
                let has_paused = !speech.held && speech.quiet >= gap;
                if speech.told {
                    if has_paused || speech.pieces.count() >= LONGEST {
                        self.finish(tell);
                    } else {
                        speech.hands_on(tell);
                    }
                    return;
                }
                let too_old = speech.pieces.keep(MOST_KEPT);
                speech.spare = speech.spare.saturating_sub(too_old);
                let was_called = self.spot(piece, tell);
                if has_paused && !was_called {
                    self.finish(tell);
                }
            }
        }
    }

    /// Someone started to speak, or the talk key went down.
    fn begin(&mut self, held: bool, tell: &mut dyn FnMut(Heard)) {
        let pieces = mem::take(&mut self.lead);
        let mut speech = Speech {
            spare: pieces.count().saturating_sub(LEAD),
            pieces,
            quiet: 0,
            held,
            is_older: false,
            told: false,
            handed: 0,
        };
        if held || self.attention == Attention::All {
            speech.begins(tell);
            self.state = State::Speaking(speech);
        } else {
            self.state = State::Speaking(speech);
            self.spot_from_before(tell);
        }
    }

    /// The spotter of the moment starts with the latest sound that is kept.
    fn spot_from_before(&mut self, tell: &mut dyn FnMut(Heard)) {
        let State::Speaking(speech) = &mut self.state else {
            return;
        };
        let sound = speech.pieces.last(SPOTTER_LEAD).to_vec();
        if let Some(spotter) = self.spotter() {
            spotter.reset();
        }
        self.spot(&sound, tell);
    }

    /// Whether the spotter of the moment heard one of its words in this sound.
    /// If so, what came after the word goes the usual way.
    fn spot(&mut self, sound: &[f32], tell: &mut dyn FnMut(Heard)) -> bool {
        let Some(spotted) = self.spotter().and_then(|spotter| spotter.hear(sound)) else {
            return false;
        };
        let before = mem::replace(&mut self.state, State::Waiting(0));
        self.care_about(Attention::All);
        let State::Speaking(mut speech) = before else {
            tell(Heard::Called(spotted.word));
            return true;
        };
        let since = spotted.since / FRAME;
        let end = speech.pieces.count().saturating_sub(since);
        let begin = end.saturating_sub(LONGEST_WORD);
        let voiced = speech.pieces.loud.range(begin..end);
        let voiced = long(voiced.filter(|is_loud| **is_loud).count());
        let word = speech.pieces.sound.range(begin * FRAME..end * FRAME);
        let word = word.copied().map(wav::to_i16).collect();
        let before = end.saturating_sub(BEFORE_A_WORD.end)..end.saturating_sub(BEFORE_A_WORD.start);
        let spoken = speech.pieces.loud.range(before);
        let after_quiet = spoken.filter(|is_loud| **is_loud).count() <= MOST_BEFORE_A_WORD;
        tell(Heard::By {
            sound: Utterance::so_far(word, false, voiced),
            after_quiet,
        });
        tell(Heard::Called(spotted.word));
        speech.pieces.keep(since);
        let Pieces { mut sound, loud } = speech.pieces;
        let (sound, _) = sound.make_contiguous().as_chunks::<FRAME>();
        for (piece, is_speech) in sound.iter().zip(loud) {
            self.follow(piece, is_speech, tell);
        }
        true
    }

    fn spotter(&mut self) -> Option<&mut Box<dyn Spotter>> {
        match self.attention {
            Attention::All => None,
            Attention::Name => self.spotters.name.as_mut(),
            Attention::Over => self.spotters.over.as_mut(),
        }
    }

    fn finish(&mut self, tell: &mut dyn FnMut(Heard)) {
        let State::Speaking(speech) = mem::replace(&mut self.state, State::Waiting(0)) else {
            return;
        };
        if !speech.told {
            return;
        }
        let Pieces { sound, loud } = speech.pieces;
        let voiced = loud.iter().filter(|is_loud| **is_loud).count();
        if voiced < LEAST_SPEECH {
            tell(Heard::Dropped);
            return;
        }
        let spare = speech.quiet.saturating_sub(TAIL) * FRAME;
        let kept = sound.len().saturating_sub(spare);
        tell(Heard::Spoke(Utterance {
            samples: sound.into_iter().take(kept).map(wav::to_i16).collect(),
            held: speech.held,
            pause: long(speech.quiet),
            voiced: long(voiced),
        }));
    }
}

/// How long so many pieces are.
fn long(pieces: usize) -> Duration {
    PIECE.saturating_mul(u32::try_from(pieces).unwrap_or(u32::MAX))
}

/// The root of the mean square, which is how loud a piece sounds.
fn loudness(piece: &[f32]) -> f32 {
    let squares: f32 = piece.iter().map(|sample| sample * sample).sum();
    (squares / piece.len().max(1) as f32).sqrt()
}

/// Loudness the way ears judge it, from 0 to 1.
pub fn level(loudness: f32) -> f32 {
    if loudness <= 0.0 {
        return 0.0;
    }
    let decibels = 20.0 * loudness.log10();
    ((decibels + LEVEL_RANGE_DB) / LEVEL_RANGE_DB).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    const LOUD: f32 = 0.3;
    /// Louder than anything else in these tests: the words of [`Listener`].
    const WORD: f32 = 0.8;

    /// Takes everything for a voice, except what is between two loudnesses.
    struct TestEar(std::ops::Range<f32>);

    impl Ear for TestEar {
        fn is_voice(&mut self, piece: &[f32]) -> bool {
            !self.0.contains(&loudness(piece))
        }
    }

    fn any_voice() -> Detector {
        Detector::with_ear(Spotters::default(), Box::new(TestEar(0.0..0.0)))
    }

    /// Hears a word some time after it has ended, as real ones do.
    #[derive(Default)]
    struct Listener {
        word: usize,
        late: usize,
        /// How much of the word there was, and how much came after it.
        of_word: usize,
        since: usize,
        /// Every sample it was given since it was told to forget.
        heard: Arc<Mutex<Vec<f32>>>,
    }

    impl Listener {
        fn new(word: usize, late: usize) -> Self {
            Self {
                word,
                late: samples(late),
                ..Self::default()
            }
        }
    }

    impl Spotter for Listener {
        fn hear(&mut self, sound: &[f32]) -> Option<Spotted> {
            self.heard.lock().unwrap().extend(sound);
            for sample in sound {
                if sample.abs() > 0.5 {
                    self.of_word += 1;
                    self.since = 0;
                } else {
                    self.since += 1;
                }
            }
            if self.of_word < samples(100) || self.since < self.late {
                return None;
            }
            self.of_word = 0;
            Some(Spotted {
                word: self.word,
                since: self.since,
            })
        }

        fn reset(&mut self) {
            self.of_word = 0;
            self.since = 0;
            self.heard.lock().unwrap().clear();
        }
    }

    /// Asleep, with a spotter that needs this many milliseconds.
    fn asleep(late: usize) -> Detector {
        let spotters = Spotters {
            name: Some(Box::new(Listener::new(0, late))),
            over: Some(Box::new(Listener::new(7, late))),
        };
        let mut detector = Detector::with_ear(spotters, Box::new(TestEar(0.0..0.0)));
        attend(&mut detector, Attention::Name);
        detector
    }

    fn attend(detector: &mut Detector, attention: Attention) -> Vec<Heard> {
        let mut heard = Vec::new();
        detector.attend(attention, false, &mut |event| heard.push(event));
        heard
    }

    fn samples(milliseconds: usize) -> usize {
        RATE as usize * milliseconds / 1000
    }

    /// A steady tone, which the detector cannot tell from a voice.
    fn tone(milliseconds: usize, loudness: f32) -> Vec<f32> {
        (0..samples(milliseconds))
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
        heard.retain(|event| !matches!(event, Heard::Level(_) | Heard::Goes(_) | Heard::By { .. }));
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
        let mut detector = any_voice();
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
        assert_eq!(utterance.pause(), Duration::from_millis(640));
        assert_eq!(utterance.wav().len(), 44 + utterance.samples.len() * 2);
    }

    #[test]
    fn what_is_being_said_is_handed_on_meanwhile() {
        let mut detector = any_voice();
        let mut heard = Vec::new();
        for part in [quiet(500), tone(1500, LOUD), quiet(1000)] {
            detector.hear(&part, &mut |event| heard.push(event));
        }
        let mut so_far = Vec::new();
        let mut whole = None;
        for event in heard {
            match event {
                Heard::Goes(utterance) => so_far.extend_from_slice(utterance.samples()),
                Heard::Spoke(utterance) => whole = Some(utterance),
                _ => {}
            }
        }
        let whole = whole.unwrap();
        // Nothing is missing at the beginning or in between, and the rest is short.
        let both = so_far.len().min(whole.samples().len());
        assert_eq!(so_far[..both], whole.samples()[..both]);
        let most = HAND_ON_EVERY * FRAME;
        assert!(whole.samples().len() - both <= most, "{both}");
        // A cough or a word to somebody else while it sleeps goes nowhere.
        let mut asleep = any_voice();
        asleep.attend(Attention::Name, false, &mut |_| {});
        asleep.hear(&tone(1500, LOUD), &mut |event| panic!("{event:?}"));
    }

    #[test]
    fn a_name_after_a_pause_is_told_from_one_in_a_sentence() {
        let by = |before: &[Vec<f32>]| {
            let mut detector = asleep(300);
            let mut found = None;
            for part in before.iter().chain(&[tone(700, WORD), quiet(1000)]) {
                detector.hear(part, &mut |event| {
                    if let Heard::By { sound, after_quiet } = event {
                        found = Some((sound.duration(), after_quiet));
                    }
                });
            }
            found.unwrap()
        };
        assert!(by(&[quiet(2000)]).1);
        // A click on the mouse before it.
        assert!(by(&[quiet(1000), tone(60, LOUD), quiet(700)]).1);
        let (length, after_quiet) = by(&[quiet(500), tone(3000, LOUD)]);
        assert!(!after_quiet);
        assert!(length <= Duration::from_millis(1500));
    }

    #[test]
    fn a_word_is_clear_and_a_few_knocks_are_not() {
        let said = |sound: &[Vec<f32>]| {
            let heard = hear(&mut any_voice(), sound);
            let is_clear = |event: &Heard| match event {
                Heard::Spoke(utterance) => Some(utterance.is_clear()),
                _ => None,
            };
            heard.iter().find_map(is_clear)
        };
        // "Stop", and a sentence with pauses to think.
        assert_eq!(said(&[tone(300, LOUD), quiet(1500)]), Some(true));
        let pauses = [tone(600, LOUD), quiet(500), tone(600, LOUD), quiet(1500)];
        assert_eq!(said(&pauses), Some(true));
        // One knock every half a second.
        let knocks: Vec<_> = (0..10)
            .flat_map(|_| [tone(80, LOUD), quiet(500)])
            .chain([quiet(1500)])
            .collect();
        assert_eq!(said(&knocks), Some(false));
        assert_eq!(said(&[tone(170, LOUD), quiet(1500)]), Some(false));
    }

    #[test]
    fn a_click_is_not_speech() {
        let mut detector = any_voice();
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
        let mut detector = any_voice();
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
        let mut detector = any_voice();
        assert_eq!(hear(&mut detector, &sound), [Heard::Started]);

        let mut detector = any_voice();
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
        let mut detector = any_voice();
        let mut heard = hear(&mut detector, &[quiet(500)]);
        assert!(heard.is_empty(), "{heard:?}");
        detector.hold(Earlier::Counts, &mut |event| heard.push(event));
        // The pause would end a request that nobody holds the key for.
        heard.extend(hear(
            &mut detector,
            &[tone(300, LOUD), quiet(1500), tone(300, LOUD), quiet(100)],
        ));
        assert_eq!(heard, [Heard::Started]);
        detector.release(true, &mut |event| heard.push(event));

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
        detector.release(true, &mut |event| heard.push(event));
        assert_eq!(heard.len(), 2);
    }

    #[test]
    fn holding_the_key_without_a_word_is_dropped() {
        let mut detector = any_voice();
        let mut heard = Vec::new();
        detector.hold(Earlier::Counts, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[quiet(1000)]));
        detector.release(true, &mut |event| heard.push(event));
        assert_eq!(heard, [Heard::Started, Heard::Dropped]);
    }

    #[test]
    fn the_key_takes_over_speech_that_has_started() {
        let mut detector = any_voice();
        let mut heard = hear(&mut detector, &[quiet(500), tone(300, LOUD)]);
        detector.hold(Earlier::Counts, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[quiet(1500)]));
        assert_eq!(heard, [Heard::Started]);
        detector.release(true, &mut |event| heard.push(event));
        assert!(matches!(&heard[1], Heard::Spoke(utterance) if utterance.was_held()));
    }

    #[test]
    fn nothing_counts_if_the_key_was_only_tapped() {
        let mut detector = any_voice();
        let mut heard = hear(&mut detector, &[quiet(1000)]);
        detector.hold(Earlier::Counts, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[tone(150, LOUD)]));
        detector.release(false, &mut |event| heard.push(event));
        assert_eq!(heard, [Heard::Started, Heard::Dropped]);
        // The key is up. That does not end anything else.
        heard.clear();
        detector.release(true, &mut |event| heard.push(event));
        assert!(heard.is_empty(), "{heard:?}");
        // What is said later is heard as ever.
        let heard = hear(&mut detector, &[quiet(1000), tone(500, LOUD), quiet(1500)]);
        assert!(
            matches!(heard.as_slice(), [Heard::Started, Heard::Spoke(said)] if !said.was_held()),
            "{heard:?}"
        );
    }

    #[test]
    fn a_tap_takes_nothing_from_what_is_being_said() {
        let mut detector = any_voice();
        let mut heard = hear(&mut detector, &[quiet(500), tone(600, LOUD)]);
        detector.hold(Earlier::Counts, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[tone(150, LOUD)]));
        detector.release(false, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[tone(400, LOUD), quiet(1500)]));
        let [Heard::Started, Heard::Spoke(said)] = heard.as_slice() else {
            panic!("{heard:?}")
        };
        assert!(!said.was_held());
        assert!(said.duration().as_millis() > 1100, "{heard:?}");
    }

    #[test]
    fn a_stop_is_heard_although_the_key_went_down_after_it() {
        // Cried out during a task, and then they reach for the key as well.
        for after in [100, 300] {
            let mut detector = any_voice();
            detector.set_pace(Pace::Word);
            let mut heard = hear(&mut detector, &[quiet(500), tone(450, LOUD), quiet(after)]);
            detector.hold(Earlier::IsApart, &mut |event| heard.push(event));
            heard.extend(hear(&mut detector, &[quiet(600)]));
            detector.release(true, &mut |event| heard.push(event));
            let [
                Heard::Started,
                Heard::Spoke(stop),
                Heard::Started,
                Heard::Dropped,
            ] = heard.as_slice()
            else {
                panic!("{heard:?}")
            };
            assert!(!stop.was_held());
        }
    }

    #[test]
    fn nothing_from_before_the_key_counts_if_it_begins_anew() {
        let mut detector = any_voice();
        // Sky-Dev reads something out for three seconds, and hears itself.
        let mut heard = hear(&mut detector, &[quiet(500), tone(3000, LOUD)]);
        detector.hold(Earlier::IsLeftOut, &mut |event| heard.push(event));
        heard.extend(hear(
            &mut detector,
            &[quiet(300), tone(500, LOUD), quiet(100)],
        ));
        detector.release(true, &mut |event| heard.push(event));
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
        let mut detector = any_voice();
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
        let mut detector = any_voice();
        // A fan starts. It is taken for speech once, for a few seconds.
        let heard = hear(&mut detector, &[quiet(500), tone(60_000, 0.05)]);
        assert_eq!(heard.len(), 2, "{heard:?}");
        let length = milliseconds(&heard[1]);
        assert!((5000..=16_000).contains(&length), "{length} ms");

        // Someone who speaks up over it is still heard.
        let heard = hear(&mut detector, &[tone(800, 0.4), tone(1500, 0.05)]);
        assert_eq!(heard.len(), 2, "{heard:?}");
        assert!(matches!(heard[1], Heard::Spoke(_)));
    }

    #[test]
    fn its_name_is_found_in_a_loud_room() {
        // Hardly louder than the fan. A request has to be clearer.
        let sound = [quiet(500), tone(25_000, 0.05), tone(1500, 0.085)];
        for (attention, begins) in [(Attention::Name, true), (Attention::All, false)] {
            let mut detector = any_voice();
            detector.attend(attention, false, &mut |_| {});
            hear(&mut detector, &sound);
            let is_open = matches!(detector.state, State::Speaking(_));
            assert_eq!(is_open, begins, "{attention:?}");
        }
    }

    #[test]
    fn a_voice_nearby_is_louder_than_one_far_away() {
        let said = |loudness| {
            let sound = [tone(400, loudness), quiet(200), tone(400, loudness)].concat();
            Utterance {
                samples: sound.into_iter().map(wav::to_i16).collect(),
                held: false,
                pause: Duration::ZERO,
                voiced: Duration::ZERO,
            }
            .loudness()
        };
        let (near, far) = (said(0.3), said(0.05));
        assert!(near > 5.0 * far && far > 0.0, "{near} and {far}");
    }

    #[test]
    fn loudness_is_reported_between_nothing_and_everything() {
        let mut levels = Vec::new();
        let mut detector = any_voice();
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

    #[test]
    fn loud_sound_that_is_no_voice_is_not_speech() {
        // A keyboard or music, louder than the voice.
        let mut detector = Detector::with_ear(Spotters::default(), Box::new(TestEar(0.3..0.5)));
        let heard = hear(&mut detector, &[quiet(500), tone(3000, 0.6), quiet(1500)]);
        assert!(heard.is_empty(), "{heard:?}");
        let heard = hear(&mut detector, &[tone(800, LOUD), quiet(1500)]);
        assert!(
            matches!(heard[..], [Heard::Started, Heard::Spoke(_)]),
            "{heard:?}"
        );
        // It does not keep a request open either.
        let sound = [tone(800, LOUD), tone(1000, 0.6), quiet(100)];
        let heard = hear(&mut detector, &sound);
        assert!(
            matches!(heard[..], [Heard::Started, Heard::Spoke(_)]),
            "{heard:?}"
        );

        // With the talk key held, everything counts.
        let mut heard = Vec::new();
        detector.hold(Earlier::Counts, &mut |event| heard.push(event));
        heard.extend(hear(&mut detector, &[tone(800, 0.6), quiet(100)]));
        detector.release(true, &mut |event| heard.push(event));
        assert!(
            matches!(heard[..], [Heard::Started, Heard::Spoke(_)]),
            "{heard:?}"
        );
    }

    #[test]
    fn asleep_nothing_is_told_but_the_name() {
        let mut detector = asleep(300);
        let mut heard = Vec::new();
        for sound in [quiet(1000), tone(2000, LOUD), quiet(2000), tone(300, WORD)] {
            // The loudness as well.
            detector.hear(&sound, &mut |event| heard.push(event));
        }
        assert!(heard.is_empty(), "{heard:?}");
        let heard = hear(&mut detector, &[quiet(3000)]);
        assert_eq!(heard, [Heard::Called(0)]);

        // It is awake now.
        let mut levels = 0;
        detector.hear(&quiet(120), &mut |event| {
            assert!(matches!(event, Heard::Level(_)), "{event:?}");
            levels += 1;
        });
        assert_eq!(levels, 2);
    }

    #[test]
    fn what_follows_the_name_is_a_request() {
        for late in [40, 300, 700] {
            let mut detector = asleep(late);
            // A breath between the name and the rest, or hardly one.
            for pause in [20, 200] {
                attend(&mut detector, Attention::Name);
                let sound = [
                    quiet(1000),
                    tone(400, LOUD),
                    tone(300, WORD),
                    quiet(pause),
                    tone(1000, LOUD),
                    quiet(1500),
                ];
                let heard = hear(&mut detector, &sound);
                let [Heard::Called(0), Heard::Started, said] = heard.as_slice() else {
                    panic!("{late}, {pause}: {heard:?}")
                };
                // Nothing of the name, and nothing from before it.
                let Heard::Spoke(utterance) = said else {
                    panic!("{heard:?}")
                };
                let loudest = utterance.samples.iter().max().unwrap();
                assert!(*loudest < 10_000, "{late}, {pause}: {loudest}");
                let length = milliseconds(said);
                let expected = 1200 + pause as u128;
                assert!(
                    (expected - 60..=expected + 60).contains(&length),
                    "{late}, {pause}: {length} ms"
                );
            }
        }
    }

    #[test]
    fn a_command_that_is_over_when_the_name_is_heard_is_not_lost() {
        let mut detector = asleep(700);
        detector.set_pace(Pace::Word);
        let sound = [quiet(500), tone(300, WORD), quiet(60), tone(200, LOUD)];
        assert!(hear(&mut detector, &sound).is_empty());
        let heard = hear(&mut detector, &[quiet(1000)]);
        assert!(
            matches!(
                heard[..],
                [Heard::Called(0), Heard::Started, Heard::Spoke(_)]
            ),
            "{heard:?}"
        );
    }

    #[test]
    fn a_quiet_room_costs_the_spotter_nothing() {
        let listener = Listener::new(0, 300);
        let given = Arc::clone(&listener.heard);
        let spotters = Spotters {
            name: Some(Box::new(listener)),
            over: None,
        };
        let mut detector = Detector::with_ear(spotters, Box::new(TestEar(0.0..0.0)));
        attend(&mut detector, Attention::Name);
        hear(&mut detector, &[quiet(5000)]);
        assert!(given.lock().unwrap().is_empty());

        // It gets a second from before the first sound, and the pause after it.
        hear(&mut detector, &[tone(500, LOUD), quiet(5000)]);
        let length = given.lock().unwrap().len();
        assert!(
            (samples(2040)..=samples(2140)).contains(&length),
            "{length}"
        );
        // The next time it starts anew.
        hear(&mut detector, &[tone(200, LOUD)]);
        let length = given.lock().unwrap().len();
        assert!(
            (samples(1100)..=samples(1150)).contains(&length),
            "{length}"
        );
    }

    #[test]
    fn television_all_day_is_not_kept() {
        let mut detector = asleep(300);
        for _ in 0..200 {
            hear(&mut detector, &[tone(300, LOUD), quiet(100)]);
        }
        let State::Speaking(speech) = &detector.state else {
            panic!("it goes on")
        };
        assert_eq!(speech.pieces.count(), MOST_KEPT);
        assert_eq!(speech.pieces.sound.len(), MOST_KEPT * FRAME);
        assert_eq!(speech.spare, 0);
        let heard = hear(&mut detector, &[tone(300, WORD), quiet(500)]);
        assert_eq!(heard, [Heard::Called(0)]);
    }

    #[test]
    fn over_its_own_voice_it_listens_for_other_words() {
        let mut detector = asleep(100);
        assert!(attend(&mut detector, Attention::Over).is_empty());
        let heard = hear(&mut detector, &[quiet(500), tone(300, WORD), quiet(1500)]);
        assert_eq!(heard, [Heard::Called(7)]);
        // Everything matters after that.
        let heard = hear(&mut detector, &[tone(500, LOUD), quiet(1500)]);
        assert_eq!(heard.len(), 2, "{heard:?}");
    }

    #[test]
    fn someone_who_speaks_while_it_wakes_is_heard_from_the_start() {
        for attention in [Attention::Name, Attention::Over] {
            let mut detector = asleep(300);
            attend(&mut detector, attention);
            assert!(hear(&mut detector, &[quiet(2000), tone(700, LOUD)]).is_empty());
            // A click on the agent, or Sky-Dev has finished speaking.
            let mut heard = attend(&mut detector, Attention::All);
            assert_eq!(heard, [Heard::Started]);
            heard.extend(hear(&mut detector, &[tone(300, LOUD), quiet(1500)]));
            assert_eq!(heard.len(), 2, "{heard:?}");
            // The sound before it, one second, 200 ms after it.
            let length = milliseconds(&heard[1]);
            assert!((1400..=1560).contains(&length), "{length} ms");
        }

        // Without anyone speaking, nothing has started.
        let mut detector = asleep(300);
        hear(&mut detector, &[quiet(2000)]);
        assert!(attend(&mut detector, Attention::All).is_empty());
    }

    #[test]
    fn what_sky_dev_said_itself_can_be_left_out() {
        // Its own voice is heard as well, until it has faded from the room.
        let mut detector = any_voice();
        attend(&mut detector, Attention::Over);
        assert_eq!(hear(&mut detector, &[quiet(500), tone(1500, LOUD)]), []);
        let mut heard = Vec::new();
        detector.attend(Attention::All, true, &mut |event| heard.push(event));
        assert_eq!(heard, []);
        assert_eq!(hear(&mut detector, &[quiet(2000)]), []);
        // Whoever speaks then is heard, and nothing from before is with it.
        let heard = hear(&mut detector, &[tone(1000, LOUD), quiet(2000)]);
        assert_eq!(heard[0], Heard::Started);
        assert!(milliseconds(&heard[1]) < 1500, "{heard:?}");

        // Something that was told already is taken back.
        let mut detector = any_voice();
        let heard = hear(&mut detector, &[quiet(500), tone(800, LOUD)]);
        assert_eq!(heard, [Heard::Started]);
        let mut heard = Vec::new();
        detector.attend(Attention::Over, true, &mut |event| heard.push(event));
        assert_eq!(heard, [Heard::Dropped]);
    }

    #[test]
    fn a_request_ends_when_it_stops_mattering() {
        let mut detector = asleep(300);
        attend(&mut detector, Attention::All);
        let mut heard = hear(&mut detector, &[quiet(500), tone(500, LOUD)]);
        heard.extend(attend(&mut detector, Attention::Over));
        // The spotter knows what was said just before.
        heard.extend(hear(&mut detector, &[tone(300, WORD), quiet(2000)]));
        assert_eq!(heard, [Heard::Started, Heard::Dropped, Heard::Called(7)]);

        // The name can be in what was said before.
        let mut heard = hear(&mut detector, &[tone(300, WORD), quiet(400)]);
        heard.extend(attend(&mut detector, Attention::Name));
        heard.retain(|event| !matches!(event, Heard::By { .. }));
        assert_eq!(heard, [Heard::Started, Heard::Dropped, Heard::Called(0)]);
    }

    #[test]
    fn the_talk_key_works_while_it_sleeps() {
        let mut detector = asleep(300);
        let mut heard = hear(&mut detector, &[quiet(2000), tone(300, LOUD)]);
        assert!(heard.is_empty(), "{heard:?}");
        // Someone was speaking already. That is meant for it too.
        detector.hold(Earlier::Counts, &mut |event| heard.push(event));
        assert_eq!(heard, [Heard::Started]);
        // What it is told to care about does not change that.
        assert!(attend(&mut detector, Attention::Over).is_empty());
        assert!(attend(&mut detector, Attention::Name).is_empty());
        let mut levels = 0;
        detector.hear(&tone(300, WORD), &mut |event| {
            assert!(
                matches!(event, Heard::Level(_) | Heard::Goes(_)),
                "{event:?}"
            );
            levels += 1;
        });
        // Every 60 ms, and what was said every 200 ms.
        assert_eq!(levels, 7);
        detector.release(true, &mut |event| heard.push(event));
        let length = milliseconds(&heard[1]);
        assert!((800..=900).contains(&length), "{length} ms");

        // It sleeps on.
        assert!(hear(&mut detector, &[quiet(500), tone(500, LOUD), quiet(2000)]).is_empty());
        let heard = hear(&mut detector, &[tone(300, WORD), quiet(500)]);
        assert_eq!(heard, [Heard::Called(0)]);
    }

    #[test]
    fn asleep_without_a_spotter_it_only_waits() {
        let mut detector = any_voice();
        attend(&mut detector, Attention::Name);
        let sound = [quiet(500), tone(500, WORD), quiet(2000), tone(500, LOUD)];
        assert!(hear(&mut detector, &sound).is_empty());
        assert_eq!(attend(&mut detector, Attention::All), [Heard::Started]);
    }
}
