//! Sky-Dev's voice, on a computer that writes down what it was told to say.

use std::time::{Duration, Instant};

use sky_core::{Language, SystemSpeaker};
use sky_fake_desktop::FakeComputer;
use sky_providers::{CancellationToken, ProviderError, ProviderId, Speaker};
use tokio::time::{sleep, timeout};

/// Longer than any test waits.
const A_LONG_STORY: Duration = Duration::from_secs(60);

/// Says it on this computer and collects the sound.
async fn speak(
    computer: &FakeComputer,
    language: Language,
    text: &str,
) -> (Result<(), ProviderError>, Vec<i16>) {
    let speaker = SystemSpeaker::new(computer.platform(), language);
    let never = CancellationToken::new();
    let mut heard = Vec::new();
    let mut on_sound = |sound: Vec<i16>| heard.extend(sound);
    let said = speaker.speak(text, &mut on_sound, &never).await;
    (said, heard)
}

#[tokio::test]
async fn a_text_becomes_sound() {
    let computer = FakeComputer::default();
    let text = "The note is saved.";
    let (said, heard) = speak(&computer, Language::English, text).await;
    assert_eq!(said, Ok(()));
    assert_eq!(heard.len(), text.len());
    assert_eq!(computer.state().done, ["say The note is saved."]);
}

#[tokio::test]
async fn it_asks_for_a_voice_that_knows_the_language() {
    let computer = FakeComputer::default();
    let (said, _) = speak(&computer, Language::Kannada, "ಸರಿ").await;
    assert_eq!(said, Ok(()));
    assert_eq!(computer.state().done, ["say in kn: ಸರಿ"]);
}

/// Waits until the voice has ended its work.
async fn until_it_is_quiet(computer: &FakeComputer) {
    let started = Instant::now();
    while computer.state().done.len() < 2 && started.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(computer.state().done, ["say Once upon a time", "hush"]);
}

#[tokio::test]
async fn it_stops_in_the_middle_when_told_to() {
    let computer = FakeComputer::default();
    computer.state().speech_takes = A_LONG_STORY;
    let speaker = SystemSpeaker::new(computer.platform(), Language::English);
    let cancel = CancellationToken::new();
    let started = Instant::now();
    let mut heard = 0;
    let mut on_sound = |sound: Vec<i16>| heard += sound.len();
    let speaking = speaker.speak("Once upon a time", &mut on_sound, &cancel);
    let (said, ()) = tokio::join!(speaking, async {
        sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    });
    assert_eq!(said, Err(ProviderError::Cancelled));
    assert_eq!(heard, 0);
    assert!(started.elapsed() < Duration::from_secs(5));
    until_it_is_quiet(&computer).await;
}

#[tokio::test]
async fn it_stops_when_nobody_waits_for_it_any_more() {
    let computer = FakeComputer::default();
    computer.state().speech_takes = A_LONG_STORY;
    let speaking = speak(&computer, Language::English, "Once upon a time");
    let gave_up = timeout(Duration::from_millis(50), speaking).await;
    assert!(gave_up.is_err());
    until_it_is_quiet(&computer).await;
}

#[tokio::test]
async fn a_computer_without_a_voice_says_what_to_do() {
    let computer = FakeComputer::default();
    computer.state().mute = true;
    let (said, heard) = speak(&computer, Language::English, "Hello.").await;
    assert!(heard.is_empty());
    let problem = match said {
        Err(ProviderError::NoVoice(problem)) => problem,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        problem,
        "Sky-Dev could not say that aloud: there is no voice. Add one in the settings of your computer."
    );
    // It is shown to the user as it is.
    assert_eq!(
        ProviderError::NoVoice(problem.clone()).explain(ProviderId::OpenAi),
        problem
    );
    assert!(computer.state().done.is_empty());
}
