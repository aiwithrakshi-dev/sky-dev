//! Sends what somebody says to ElevenLabs while they are still speaking, so that the text is
//! there a moment after they have finished.
//!
//! The connection is opened as soon as somebody begins, and that takes a moment. No sound goes
//! through it before this computer has found that it is the user. If anything goes wrong, the
//! whole sentence is sent the usual way.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

use sky_providers::{Client, Live, ProviderError, Transcript};
use sky_voice::Utterance;
use tauri::{AppHandle, async_runtime::JoinHandle};
use tokio::sync::mpsc;

use super::{
    language,
    owner::{self, Who},
    with,
};

/// When it is looked whose voice it is. Before the first one there is too little to tell.
const LOOKS: [Duration; 2] = [Duration::from_millis(1300), Duration::from_millis(2600)];
/// After so many failures in a row, such as behind a proxy, it is not tried any more until
/// something about the listening has changed.
const MOST_FAILURES: u8 = 2;
static FAILURES: AtomicU8 = AtomicU8::new(0);

/// Something that is being said, on its way.
pub struct Ahead {
    pieces: mpsc::UnboundedSender<Utterance>,
    /// Ends with the connection, and with how many samples were sent.
    sending: JoinHandle<Result<(Live, usize), ProviderError>>,
}

/// The way may be free now.
pub fn try_again() {
    FAILURES.store(0, Ordering::Relaxed);
}

fn has_failed(error: &ProviderError) {
    // The reason inside may quote the request, so it stays out.
    tracing::info!(%error, "speech is not understood live");
    FAILURES.fetch_add(1, Ordering::Relaxed);
}

impl Ahead {
    /// Somebody has begun to speak at `began`.
    pub fn begin(app: &AppHandle, client: Arc<Client>, began: Instant) -> Option<Self> {
        if FAILURES.load(Ordering::Relaxed) >= MOST_FAILURES {
            return None;
        }
        let (pieces, waiting) = mpsc::unbounded_channel();
        let sending = tauri::async_runtime::spawn(send(app.clone(), client, began, waiting));
        Some(Self { pieces, sending })
    }

    pub fn goes(&self, piece: Utterance) {
        // The other end is gone if it has failed. That shows in the end.
        let _ = self.pieces.send(piece);
    }

    /// They have finished, and it was the user. `whole` is all that they have said.
    pub async fn finish(self, whole: &Utterance) -> Result<Transcript, ProviderError> {
        let Self { pieces, sending } = self;
        drop(pieces);
        let done = async {
            let (mut live, sent) = sending.await.map_err(|_| ProviderError::Interrupted)??;
            let rest = whole.samples().get(sent..).unwrap_or_default();
            live.hear(rest).await?;
            live.finish().await
        };
        let done = done.await;
        match &done {
            Ok(_) => try_again(),
            Err(error) => has_failed(error),
        }
        done
    }
}

async fn send(
    app: AppHandle,
    client: Arc<Client>,
    began: Instant,
    mut pieces: mpsc::UnboundedReceiver<Utterance>,
) -> Result<(Live, usize), ProviderError> {
    let language = language(&app).code();
    let connecting = client.listen_live(language);
    tokio::pin!(connecting);
    let mut live: Option<Live> = None;
    let mut heard: Vec<i16> = Vec::new();
    let mut voiced = Duration::ZERO;
    let mut sent = 0;
    let mut looks = LOOKS.into_iter().peekable();
    let mut is_theirs = false;
    loop {
        tokio::select! {
            connected = &mut connecting, if live.is_none() => live = Some(connected?),
            piece = pieces.recv() => {
                let Some(piece) = piece else { break };
                heard.extend_from_slice(piece.samples());
                voiced += piece.voiced();
                let so_far = Utterance::so_far(heard.clone(), piece.was_held(), voiced);
                if !is_theirs && looks.next_if(|at| so_far.duration() >= *at).is_some() {
                    is_theirs = is_surely_theirs(&app, &so_far, began).await;
                }
            }
        }
        if is_theirs && let Some(live) = &mut live {
            live.hear(heard.get(sent..).unwrap_or_default()).await?;
            sent = heard.len();
        }
    }
    let live = match live {
        Some(live) => live,
        None => connecting.await?,
    };
    Ok((live, sent))
}

/// Whether this is the user, and nobody else in the room and not Sky-Dev itself. In doubt it
/// is not, and the whole sentence is looked at in the end.
async fn is_surely_theirs(app: &AppHandle, so_far: &Utterance, began: Instant) -> bool {
    if so_far.was_held() {
        return true;
    }
    let is_its_own = with(app, |inner| inner.heard_itself(began, Instant::now()));
    !is_its_own && so_far.is_clear() && owner::who(app, so_far, false).await == Who::Them
}
