//! Downloads from a server on this computer, and a pretend engine that says
//! what it was given.

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use sky_providers::{CancellationToken, ProviderError, Transcriber};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::{sleep, timeout},
};

use crate::{
    LocalTranscriber, Model, Whisper, WhisperError,
    engine::Engine,
    library::{Pace, hex},
};

const PATIENCE: Duration = Duration::from_secs(10);
/// Every download in these tests has this many bytes.
const SIZE: usize = 200_000;

/// One prepared answer.
struct Answer {
    /// With 0 the server hangs up without a word.
    status: u16,
    headers: String,
    body: Vec<u8>,
    /// What the answer says about its length, which may be more than there is.
    length: usize,
    /// Keep the connection open and send nothing more.
    hang: bool,
}

fn answer(status: u16, body: &[u8]) -> Answer {
    Answer {
        status,
        headers: String::new(),
        body: body.to_vec(),
        length: body.len(),
        hang: false,
    }
}

/// All of `content`, of which only the first part arrives.
fn cut_off(content: &[u8], arrives: usize) -> Answer {
    Answer {
        length: content.len(),
        ..answer(200, &content[..arrives])
    }
}

/// The rest of `content`, from `start`.
fn rest(content: &[u8], start: usize) -> Answer {
    Answer {
        headers: format!(
            "Content-Range: bytes {start}-{}/{}\r\n",
            content.len() - 1,
            content.len()
        ),
        ..answer(206, &content[start..])
    }
}

struct Server {
    source: String,
    /// The heads of the requests, in small letters.
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Gives each answer once, in order.
    async fn start(answers: Vec<Answer>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let source = format!("http://{}/files", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        tokio::spawn(async move {
            for answer in answers {
                let (mut connection, _) = listener.accept().await.unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(connection.read_u8().await.unwrap());
                }
                log.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&head).to_lowercase());
                if answer.status == 0 {
                    continue;
                }
                let head = format!(
                    "HTTP/1.1 {} Test\r\nConnection: close\r\nContent-Length: {}\r\n{}\r\n",
                    answer.status, answer.length, answer.headers
                );
                connection.write_all(head.as_bytes()).await.unwrap();
                // The other side may have hung up already.
                let _ = connection.write_all(&answer.body).await;
                if answer.hang {
                    let _ = connection.read(&mut [0]).await;
                }
            }
        });
        Self { source, requests }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// A folder that is gone after the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "sky-whisper-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        // It is not created, because Sky-Dev has to do that.
        Self(std::env::temp_dir().join(name))
    }

    fn files(&self) -> Vec<String> {
        let Ok(files) = fs::read_dir(&self.0) else {
            return Vec::new();
        };
        files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn model(id: &'static str, content: &[u8]) -> Model {
    Model {
        id,
        name: id,
        about: "",
        bytes: content.len() as u64,
        file: leak(format!("ggml-{id}.bin")),
        sha256: leak(hex(&Sha256::digest(content))),
    }
}

fn whisper(folder: &Folder, source: &str, models: Vec<Model>, idle: Duration) -> Arc<Whisper> {
    Arc::new(Whisper::with(
        folder.0.clone(),
        source.to_owned(),
        Box::leak(models.into_boxed_slice()),
        pretend,
        Pace {
            idle,
            retry: Duration::from_millis(20),
        },
    ))
}

/// Something that does not look the same everywhere.
fn content(seed: u8) -> Vec<u8> {
    (0..SIZE)
        .map(|index| (index % 251) as u8 ^ (index / 251) as u8 ^ seed)
        .collect()
}

/// How many models were loaded, by the pretend engine.
static LOADED: AtomicUsize = AtomicUsize::new(0);
/// How many calculations ended because they were told to.
static ENDED: AtomicUsize = AtomicUsize::new(0);

struct Pretend {
    /// Works until it is stopped.
    endless: bool,
    /// Takes a moment.
    slow: bool,
}

fn pretend(bytes: &[u8]) -> Result<Box<dyn Engine>, WhisperError> {
    LOADED.fetch_add(1, Ordering::Relaxed);
    Ok(Box::new(Pretend {
        endless: bytes.starts_with(b"endless"),
        slow: bytes.starts_with(b"slow"),
    }))
}

impl Engine for Pretend {
    fn hear(
        &mut self,
        sound: &[f32],
        language: Option<&str>,
        stop: &AtomicBool,
    ) -> Result<String, WhisperError> {
        if self.slow {
            std::thread::sleep(Duration::from_millis(100));
        }
        if self.endless {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            ENDED.fetch_add(1, Ordering::Relaxed);
            return Err(WhisperError::Cancelled);
        }
        Ok(format!(
            " [Music] Heard {} samples in {}.",
            sound.len(),
            language.unwrap_or("any language")
        ))
    }
}

/// Puts models into the folder as if they had been downloaded.
fn on_disk(folder: &Folder, files: &[(&'static str, &[u8])], idle: Duration) -> Arc<Whisper> {
    fs::create_dir_all(&folder.0).unwrap();
    let models = files
        .iter()
        .map(|(id, content)| {
            let model = model(id, content);
            fs::write(folder.0.join(model.file), content).unwrap();
            model
        })
        .collect();
    whisper(folder, "http://127.0.0.1:1", models, idle)
}

async fn listen(whisper: &Arc<Whisper>, model: &str) -> sky_providers::Result<String> {
    let transcriber = LocalTranscriber::new(Arc::clone(whisper));
    let transcript = transcriber
        .transcribe(
            model,
            Some("en"),
            &sky_voice::test_sound(),
            &CancellationToken::new(),
        )
        .await?;
    assert_eq!(transcript.usage, sky_providers::Usage::default());
    Ok(transcript.text)
}

async fn until(what: &str, mut is: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is() {
        assert!(started.elapsed() < PATIENCE, "{what} did not happen");
        sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn a_model_is_downloaded_once_and_then_used() {
    let content = content(1);
    let server = Server::start(vec![answer(200, &content)]).await;
    let folder = Folder::new();
    let whisper = whisper(
        &folder,
        &server.source,
        vec![model("a", &content)],
        PATIENCE,
    );
    let model = whisper.find("a").unwrap();
    assert!(!whisper.has(model));

    whisper.download(model).await.unwrap();
    assert!(whisper.has(model));
    assert_eq!(whisper.progress(), None);
    assert_eq!(folder.files(), ["ggml-a.bin"]);
    // What is there already is not downloaded again.
    whisper.download(model).await.unwrap();
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("get /files/ggml-a.bin "));
    assert!(requests[0].contains("user-agent: sky-dev/"));
    assert!(!requests[0].contains("range:"));

    // One second of sound, as sky-voice records it.
    let text = listen(&whisper, "a").await.unwrap();
    assert_eq!(text, "Heard 16000 samples in en.");
}

#[tokio::test]
async fn a_download_that_breaks_off_goes_on_where_it_stopped() {
    let content = content(2);
    let (first, second) = (SIZE / 4, SIZE / 2);
    let mut middle = rest(&content, first);
    middle.body.truncate(second - first);
    let server = Server::start(vec![
        cut_off(&content, first),
        middle,
        rest(&content, second),
    ])
    .await;
    let folder = Folder::new();
    let whisper = whisper(
        &folder,
        &server.source,
        vec![model("a", &content)],
        PATIENCE,
    );

    whisper.download(whisper.find("a").unwrap()).await.unwrap();
    assert_eq!(fs::read(folder.0.join("ggml-a.bin")).unwrap(), content);
    assert_eq!(folder.files().len(), 1);
    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    assert!(requests[1].contains(&format!("range: bytes={first}-\r\n")));
    assert!(requests[2].contains(&format!("range: bytes={second}-\r\n")));
}

#[tokio::test]
async fn what_arrived_is_kept_for_the_next_try() {
    let content = content(8);
    let mut answers = vec![cut_off(&content, SIZE / 4)];
    answers.extend((0..4).map(|_| answer(0, b"")));
    let server = Server::start(answers).await;
    let folder = Folder::new();
    let whisper = whisper(
        &folder,
        &server.source,
        vec![model("a", &content)],
        PATIENCE,
    );
    let model = whisper.find("a").unwrap();
    assert_eq!(whisper.kept(model), 0);
    assert!(whisper.download(model).await.is_err());
    assert_eq!(whisper.kept(model), SIZE as u64 / 4);
    assert!(!whisper.has(model));
    // Someone who does not want it after all can get rid of it.
    whisper.remove(model).unwrap();
    assert_eq!(whisper.kept(model), 0);
    assert_eq!(folder.files(), Vec::<String>::new());
}

#[tokio::test]
async fn a_server_that_cannot_go_on_starts_over() {
    let content = content(3);
    let server = Server::start(vec![cut_off(&content, SIZE / 2), answer(200, &content)]).await;
    let folder = Folder::new();
    let whisper = whisper(
        &folder,
        &server.source,
        vec![model("a", &content)],
        PATIENCE,
    );

    whisper.download(whisper.find("a").unwrap()).await.unwrap();
    assert_eq!(fs::read(folder.0.join("ggml-a.bin")).unwrap(), content);
}

#[tokio::test]
async fn only_the_expected_file_is_kept() {
    let expected = content(4);
    let longer = [&*expected, b"!"].concat();
    for (what, sent) in [("another file", content(5)), ("more than the file", longer)] {
        let server = Server::start(vec![answer(200, &sent)]).await;
        let folder = Folder::new();
        let whisper = whisper(
            &folder,
            &server.source,
            vec![model("a", &expected)],
            PATIENCE,
        );
        let model = whisper.find("a").unwrap();

        let result = whisper.download(model).await;
        assert_eq!(result, Err(WhisperError::WrongFile), "{what}");
        assert!(!whisper.has(model), "{what}");
        assert_eq!(folder.files(), Vec::<String>::new(), "{what}");
    }
}

#[tokio::test]
async fn why_there_is_no_model_is_said() {
    let content = content(6);
    let server = Server::start(vec![answer(503, b"busy"), answer(416, b"")]).await;
    let folder = Folder::new();
    let refused = whisper(
        &folder,
        &server.source,
        vec![model("a", &content)],
        PATIENCE,
    );
    let half = refused.find("a").unwrap();
    fs::create_dir_all(&folder.0).unwrap();
    fs::write(folder.0.join("ggml-a.bin.part"), &content[..SIZE / 2]).unwrap();
    assert_eq!(
        refused.download(half).await,
        Err(WhisperError::Refused(503))
    );
    // Asking a server that says no again and again helps nobody. What is there
    // may still be of use.
    assert_eq!(server.requests().len(), 1);
    assert_eq!(refused.kept(half), SIZE as u64 / 2);
    // Unless the server says that it is not.
    assert_eq!(
        refused.download(half).await,
        Err(WhisperError::Refused(416))
    );
    assert_eq!(folder.files(), Vec::<String>::new());

    // A connection that breaks off may be there again in a moment.
    let server = Server::start((0..4).map(|_| answer(0, b"")).collect()).await;
    let alone = whisper(
        &folder,
        &server.source,
        vec![model("a", &content)],
        PATIENCE,
    );
    assert_eq!(
        alone.download(alone.find("a").unwrap()).await,
        Err(WhisperError::Unreachable)
    );
    assert_eq!(server.requests().len(), 4);
    assert_eq!(folder.files(), Vec::<String>::new());
}

#[tokio::test]
async fn a_download_can_be_cancelled_and_there_is_only_one() {
    let content = content(7);
    let server = Server::start(vec![Answer {
        hang: true,
        ..cut_off(&content, SIZE / 2)
    }])
    .await;
    let folder = Folder::new();
    let whisper = whisper(
        &folder,
        &server.source,
        vec![model("a", &content), model("b", b"other")],
        PATIENCE,
    );
    let download = {
        let whisper = Arc::clone(&whisper);
        tokio::spawn(async move { whisper.download(whisper.find("a").unwrap()).await })
    };
    until("half of the download", || {
        whisper
            .progress()
            .is_some_and(|progress| progress.received == SIZE as u64 / 2)
    })
    .await;
    let progress = whisper.progress().unwrap();
    assert_eq!((progress.model, progress.total), ("a", SIZE as u64));
    assert_eq!(folder.files(), ["ggml-a.bin.part"]);
    assert_eq!(
        whisper.download(whisper.find("b").unwrap()).await,
        Err(WhisperError::Busy)
    );

    whisper.cancel_download();
    let result = timeout(PATIENCE, download).await.unwrap().unwrap();
    assert_eq!(result, Err(WhisperError::Cancelled));
    assert_eq!(whisper.progress(), None);
    assert_eq!(folder.files(), Vec::<String>::new());
    // There is nothing left to cancel.
    whisper.cancel_download();
}

#[tokio::test]
async fn without_the_right_file_the_user_is_told_what_to_do() {
    let folder = Folder::new();
    let whisper = on_disk(&folder, &[("a", b"what was downloaded")], PATIENCE);
    let file = folder.0.join("ggml-a.bin");
    // One letter is different. The length is still right.
    fs::write(&file, b"what was downloadeD").unwrap();
    assert!(whisper.has(whisper.find("a").unwrap()));

    let told = |error: WhisperError| Err(ProviderError::OnDevice(error.to_string()));
    assert_eq!(listen(&whisper, "a").await, told(WhisperError::Damaged));
    assert!(!file.exists());
    assert_eq!(
        listen(&whisper, "a").await,
        told(WhisperError::NotDownloaded)
    );
    assert_eq!(
        listen(&whisper, "z").await,
        told(WhisperError::NotDownloaded)
    );
    assert!(!whisper.is_loaded());
}

#[tokio::test]
async fn nobody_waits_so_the_calculation_ends() {
    let folder = Folder::new();
    let whisper = on_disk(&folder, &[("a", b"endless")], PATIENCE);
    let transcriber = LocalTranscriber::new(Arc::clone(&whisper));
    let sound = sky_voice::test_sound();

    let cancel = CancellationToken::new();
    let (result, ()) = tokio::join!(transcriber.transcribe("a", None, &sound, &cancel), async {
        sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    });
    assert_eq!(result.unwrap_err(), ProviderError::Cancelled);
    until("the end after cancelling", || {
        ENDED.load(Ordering::Relaxed) == 1
    })
    .await;

    // Here nobody says so. They just stop waiting.
    let cancel = CancellationToken::new();
    let work = transcriber.transcribe("a", None, &sound, &cancel);
    assert!(timeout(Duration::from_millis(50), work).await.is_err());
    until("the end after giving up", || {
        ENDED.load(Ordering::Relaxed) == 2
    })
    .await;
}

#[tokio::test]
async fn a_model_stays_in_memory_only_while_it_is_needed() {
    let folder = Folder::new();
    let whisper = on_disk(&folder, &[("a", b"first")], Duration::from_millis(200));
    let before = LOADED.load(Ordering::Relaxed);
    listen(&whisper, "a").await.unwrap();
    assert!(whisper.is_loaded());
    until("freeing the memory", || !whisper.is_loaded()).await;

    // It is loaded again when someone speaks, and freed again.
    listen(&whisper, "a").await.unwrap();
    assert!(whisper.is_loaded());
    until("freeing the memory again", || !whisper.is_loaded()).await;
    // Other tests load models too.
    assert!(LOADED.load(Ordering::Relaxed) >= before + 2);
}

#[tokio::test]
async fn a_model_nobody_waited_for_is_freed_as_well() {
    let folder = Folder::new();
    // The endless one of the other test would confuse its count.
    let whisper = on_disk(&folder, &[("a", b"slow")], Duration::from_millis(200));
    let transcriber = LocalTranscriber::new(Arc::clone(&whisper));
    let cancel = CancellationToken::new();
    let sound = sky_voice::test_sound();
    let work = transcriber.transcribe("a", None, &sound, &cancel);
    assert!(timeout(Duration::from_millis(20), work).await.is_err());
    until("loading the model", || whisper.is_loaded()).await;
    until("freeing the memory", || !whisper.is_loaded()).await;
}

#[tokio::test]
async fn a_model_can_be_ready_before_anyone_speaks() {
    let folder = Folder::new();
    let whisper = on_disk(&folder, &[("a", b"first")], Duration::from_millis(200));
    let transcriber = LocalTranscriber::new(Arc::clone(&whisper));
    transcriber.prepare("a").await.unwrap();
    assert!(whisper.is_loaded());
    // Nobody said anything after all.
    until("freeing the memory", || !whisper.is_loaded()).await;
    assert_eq!(
        transcriber.prepare("z").await,
        Err(WhisperError::NotDownloaded)
    );
}

#[tokio::test]
async fn a_model_that_is_deleted_is_gone_from_memory_too() {
    let folder = Folder::new();
    let whisper = on_disk(&folder, &[("a", b"first"), ("b", b"second")], PATIENCE);
    listen(&whisper, "a").await.unwrap();
    // It takes the place of the first one.
    listen(&whisper, "b").await.unwrap();
    whisper.remove(whisper.find("a").unwrap()).unwrap();
    assert!(whisper.is_loaded(), "the other one is still in use");
    whisper.remove(whisper.find("b").unwrap()).unwrap();
    assert!(!whisper.is_loaded());
    assert_eq!(folder.files(), Vec::<String>::new());
    // Deleting what is not there is no problem.
    whisper.remove(whisper.find("b").unwrap()).unwrap();
}
