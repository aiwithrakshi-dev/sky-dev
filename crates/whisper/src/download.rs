//! Fetches a model, once.
//!
//! What arrives goes into a file with another name. Only when it is complete
//! and its checksum is right does it get the name under which it is used. If
//! the connection breaks, what is there is kept, and the next try asks for the
//! rest.

use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

use reqwest::{
    Client, Response, StatusCode,
    header::{CONTENT_RANGE, RANGE},
};
use sha2::{Digest, Sha256};
use sky_providers::CancellationToken;
use tokio::{
    fs::{self, File, OpenOptions},
    io::{AsyncReadExt, AsyncWriteExt},
    time::{sleep, timeout},
};

use crate::{
    WhisperError,
    catalog::Model,
    library::{Whisper, delete, hex, lock},
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Nothing arrived for this long, so nothing will.
const SILENCE: Duration = Duration::from_secs(30);
/// How often it is tried again by itself while nothing new arrives.
const RETRIES: u32 = 3;
/// How much of a file is read at once.
const BLOCK: usize = 256 * 1024;

type Result<T> = std::result::Result<T, WhisperError>;

/// How far a download is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The model that is being downloaded.
    pub model: &'static str,
    pub received: u64,
    pub total: u64,
}

/// The download that is going on.
pub(crate) struct Running {
    progress: Progress,
    cancel: CancellationToken,
}

/// Forgets a download when it is over, however it ends.
struct Over<'a>(&'a Whisper);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        *lock(&self.0.running) = None;
    }
}

/// The part of a file that is on this computer already.
struct Begun {
    received: u64,
    /// Of what was received.
    checksum: Sha256,
}

impl Begun {
    fn nothing() -> Self {
        Self {
            received: 0,
            checksum: Sha256::new(),
        }
    }
}

impl Whisper {
    /// The download that is going on, if there is one.
    #[must_use]
    pub fn progress(&self) -> Option<Progress> {
        lock(&self.running).as_ref().map(|running| running.progress)
    }

    /// Ends the download that is going on, and deletes what arrived of it.
    pub fn cancel_download(&self) {
        if let Some(running) = &*lock(&self.running) {
            running.cancel.cancel();
        }
    }

    /// Fetches a model. Returns once it is complete and was checked.
    pub async fn download(&self, model: &'static Model) -> Result<()> {
        let cancel = CancellationToken::new();
        {
            let mut running = lock(&self.running);
            if running.is_some() {
                return Err(WhisperError::Busy);
            }
            *running = Some(Running {
                progress: Progress {
                    model: model.id,
                    received: 0,
                    total: model.bytes,
                },
                cancel: cancel.clone(),
            });
        }
        let _over = Over(self);
        if self.has(model) {
            return Ok(());
        }

        let started = Instant::now();
        let part = self.part(model);
        let done = tokio::select! {
            done = self.fetch(model, &part) => done,
            () = cancel.cancelled() => Err(WhisperError::Cancelled),
        };
        match &done {
            Ok(()) => tracing::info!(
                model = model.id,
                seconds = started.elapsed().as_secs(),
                "speech model downloaded"
            ),
            Err(error) => {
                tracing::info!(model = model.id, reason = ?error, "speech model not downloaded");
                // Nobody will ask for the rest of these.
                if matches!(error, WhisperError::Cancelled | WhisperError::WrongFile) {
                    delete(&part)?;
                }
            }
        }
        done
    }

    async fn fetch(&self, model: &Model, part: &Path) -> Result<()> {
        fs::create_dir_all(&self.folder).await.map_err(disk)?;
        let http = Client::builder()
            .user_agent(concat!("Sky-Dev/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(CONNECT_TIMEOUT)
            // Only the tests have a source without a secure connection.
            .https_only(self.source.starts_with("https:"))
            .build()
            .map_err(|error| {
                tracing::error!(%error, "could not set up secure connections");
                WhisperError::Unreachable
            })?;

        let mut best = 0;
        let mut failures = 0;
        while let Err(error) = self.fetch_rest(&http, model, part).await {
            if !matches!(error, WhisperError::Unreachable | WhisperError::Interrupted) {
                return Err(error);
            }
            // A connection that breaks now and then still gets there.
            let received = self.progress().map_or(0, |progress| progress.received);
            failures = if received > best { 1 } else { failures + 1 };
            best = best.max(received);
            if failures > RETRIES {
                return Err(error);
            }
            tracing::info!(failures, "the download broke off, and is tried again");
            sleep(self.pace.retry * 2_u32.pow(failures - 1)).await;
        }
        fs::rename(part, self.path(model)).await.map_err(disk)
    }

    /// Fetches what is missing, in one request.
    async fn fetch_rest(&self, http: &Client, model: &Model, part: &Path) -> Result<()> {
        let mut begun = begun(part, model).await?;
        self.report(begun.received);
        if begun.received < model.bytes {
            let mut request = http.get(format!("{}/{}", self.source, model.file));
            if begun.received > 0 {
                request = request.header(RANGE, format!("bytes={}-", begun.received));
            }
            let mut response = request.send().await.map_err(|error| {
                // Without the address, which is always the same.
                let error = error.without_url();
                tracing::info!(%error, "no connection for the download");
                WhisperError::Unreachable
            })?;
            let mut file = match response.status() {
                StatusCode::PARTIAL_CONTENT
                    if begun.received > 0 && continues(&response, begun.received) =>
                {
                    OpenOptions::new().append(true).open(part).await
                }
                StatusCode::OK => {
                    begun = Begun::nothing();
                    File::create(part).await
                }
                status => {
                    let does_not_fit = matches!(
                        status,
                        StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE
                    );
                    if does_not_fit {
                        // The next try starts from the beginning.
                        delete(part)?;
                    }
                    return Err(WhisperError::Refused(status.as_u16()));
                }
            }
            .map_err(disk)?;
            let received = self
                .receive(&mut response, &mut file, &mut begun, model)
                .await;
            // What arrived is kept, whatever happened then.
            file.flush().await.map_err(disk)?;
            file.sync_all().await.map_err(disk)?;
            received?;
        }
        if begun.received < model.bytes {
            return Err(WhisperError::Interrupted);
        }
        if hex(&begun.checksum.finalize()) == model.sha256 {
            Ok(())
        } else {
            Err(WhisperError::WrongFile)
        }
    }

    async fn receive(
        &self,
        response: &mut Response,
        file: &mut File,
        begun: &mut Begun,
        model: &Model,
    ) -> Result<()> {
        loop {
            let piece = match timeout(SILENCE, response.chunk()).await {
                Ok(Ok(Some(piece))) => piece,
                Ok(Ok(None)) => return Ok(()),
                Ok(Err(_)) | Err(_) => return Err(WhisperError::Interrupted),
            };
            begun.received += piece.len() as u64;
            if begun.received > model.bytes {
                return Err(WhisperError::WrongFile);
            }
            begun.checksum.update(&piece);
            file.write_all(&piece).await.map_err(disk)?;
            self.report(begun.received);
        }
    }

    fn report(&self, received: u64) {
        if let Some(running) = &mut *lock(&self.running) {
            running.progress.received = received;
        }
    }
}

/// What an earlier try left behind.
async fn begun(part: &Path, model: &Model) -> Result<Begun> {
    let mut file = match File::open(part).await {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Begun::nothing()),
        Err(error) => return Err(disk(error)),
    };
    let mut begun = Begun::nothing();
    let mut block = vec![0; BLOCK];
    loop {
        let count = file.read(&mut block).await.map_err(disk)?;
        if count == 0 {
            return Ok(begun);
        }
        begun.received += count as u64;
        if begun.received > model.bytes {
            drop(file);
            delete(part)?;
            return Ok(Begun::nothing());
        }
        begun.checksum.update(&block[..count]);
    }
}

/// Whether the answer goes on exactly where the file on this computer ends.
fn continues(response: &Response, received: u64) -> bool {
    response
        .headers()
        .get(CONTENT_RANGE)
        .and_then(|range| range.to_str().ok())
        .is_some_and(|range| range.starts_with(&format!("bytes {received}-")))
}

fn disk(error: io::Error) -> WhisperError {
    tracing::warn!(kind = ?error.kind(), "could not store the speech model");
    WhisperError::disk(&error)
}
