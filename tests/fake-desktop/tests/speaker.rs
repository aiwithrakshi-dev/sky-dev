//! Sky-Dev's voice, on a computer that writes down what it was told to say.

use std::time::{Duration, Instant};

use sky_core::{Language, SystemSpeaker};
use sky_fake_desktop::FakeComputer;
use sky_providers::{CancellationToken, ProviderError, ProviderId, Speaker};
use tokio::time::{sleep, timeout};

/// Longer than any test waits.
const A_LONG_STORY: Duration = Duration::from_secs(60);

#[tokio::test]
async fn the_text_is_said_and_then_it_is_over() {
    let computer = FakeComputer::default();
    let speaker = SystemSpeaker::new(computer.platform(), Language::English);
    let cancel = CancellationToken::new();
    assert_eq!(speaker.speak("The note is saved.", &cancel).await, Ok(()));
    assert_eq!(computer.state().done, ["say The note is saved."]);
}

#[tokio::test]
async fn it_asks_for_a_voice_that_knows_the_language() {
    let computer = FakeComputer::default();
    let speaker = SystemSpeaker::new(computer.platform(), Language::Kannada);
    let cancel = CancellationToken::new();
    assert_eq!(speaker.speak("ಸರಿ", &cancel).await, Ok(()));
    assert_eq!(computer.state().done, ["say in kn: ಸರಿ"]);
}

#[tokio::test]
async fn it_stops_in_the_middle_of_a_word_when_told_to() {
    let computer = FakeComputer::default();
    computer.state().speech_takes = A_LONG_STORY;
    let speaker = SystemSpeaker::new(computer.platform(), Language::English);
    let cancel = CancellationToken::new();
    let started = Instant::now();
    let (said, ()) = tokio::join!(speaker.speak("Once upon a time", &cancel), async {
        sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    });
    // Being told to stop is not a failure.
    assert_eq!(said, Ok(()));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(computer.state().done, ["say Once upon a time", "hush"]);
}

#[tokio::test]
async fn it_stops_when_nobody_waits_for_the_end_any_more() {
    let computer = FakeComputer::default();
    computer.state().speech_takes = A_LONG_STORY;
    let speaker = SystemSpeaker::new(computer.platform(), Language::English);
    let cancel = CancellationToken::new();
    let gave_up = timeout(
        Duration::from_millis(50),
        speaker.speak("Once upon a time", &cancel),
    );
    assert!(gave_up.await.is_err());
    // The voice notices within a moment.
    let started = Instant::now();
    while computer.state().done.len() < 2 && started.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(computer.state().done, ["say Once upon a time", "hush"]);
}

#[tokio::test]
async fn a_computer_without_a_loudspeaker_says_what_to_do() {
    let computer = FakeComputer::default();
    computer.state().mute = true;
    let speaker = SystemSpeaker::new(computer.platform(), Language::English);
    let said = speaker.speak("Hello.", &CancellationToken::new()).await;
    let problem = match said {
        Err(ProviderError::NoVoice(problem)) => problem,
        other => panic!("{other:?}"),
    };
    assert!(problem.contains("no loudspeaker"), "{problem}");
    assert!(problem.contains("Check that a loudspeaker"), "{problem}");
    // It is shown to the user as it is.
    assert_eq!(
        ProviderError::NoVoice(problem.clone()).explain(ProviderId::OpenAi),
        problem
    );
    assert!(computer.state().done.is_empty());
}
