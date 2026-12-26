use std::{
    future::pending,
    sync::{Mutex, MutexGuard},
};

use sky_core::{Confirmation, Event, HandedBack, Person};
use tokio::sync::Notify;

/// How the pretend user reacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    Yes,
    No,
    /// Yes, and what Sky-Dev takes for a password is none.
    ItIsNoSecret,
    /// Has left the room.
    Never,
}

pub struct FakePerson {
    answers: Answers,
    confirmations: Mutex<Vec<Confirmation>>,
    /// What only they may do.
    handed_over: Mutex<Vec<String>>,
    events: Mutex<Vec<Event>>,
    /// What the user does before answering.
    when_asked: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// What the user does when a step is shown to them.
    when_shown: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// What the user does when a guide waits for them.
    when_it_is_their_turn: Mutex<Option<Box<dyn FnMut() + Send>>>,
    /// How often they let Sky-Dev go on spending. Without one, as often as it
    /// asks.
    pub spends: Mutex<Option<u32>>,
    /// Signals every event and question.
    pub noticed: Notify,
}

impl FakePerson {
    pub fn new(answers: Answers) -> Self {
        Self {
            answers,
            confirmations: Mutex::default(),
            handed_over: Mutex::default(),
            events: Mutex::default(),
            when_asked: Mutex::default(),
            when_shown: Mutex::default(),
            when_it_is_their_turn: Mutex::default(),
            spends: Mutex::default(),
            noticed: Notify::new(),
        }
    }

    pub fn when_asked(&self, action: impl FnOnce() + Send + 'static) {
        *self.when_asked.lock().unwrap() = Some(Box::new(action));
    }

    pub fn when_shown(&self, action: impl FnOnce() + Send + 'static) {
        *self.when_shown.lock().unwrap() = Some(Box::new(action));
    }

    /// Called for every step of a guide.
    pub fn when_it_is_their_turn(&self, action: impl FnMut() + Send + 'static) {
        *self.when_it_is_their_turn.lock().unwrap() = Some(Box::new(action));
    }

    pub fn confirmations(&self) -> MutexGuard<'_, Vec<Confirmation>> {
        self.confirmations.lock().unwrap()
    }

    pub fn handed_over(&self) -> Vec<String> {
        self.handed_over.lock().unwrap().clone()
    }

    pub fn events(&self) -> MutexGuard<'_, Vec<Event>> {
        self.events.lock().unwrap()
    }
}

#[async_trait::async_trait]
impl Person for FakePerson {
    async fn confirm(&self, confirmation: &Confirmation) -> bool {
        self.confirmations().push(confirmation.clone());
        self.noticed.notify_one();
        let action = self.when_asked.lock().unwrap().take();
        if let Some(action) = action {
            action();
        }
        match self.answers {
            Answers::Yes | Answers::ItIsNoSecret => true,
            Answers::No => false,
            Answers::Never => pending().await,
        }
    }

    async fn answer(&self, _question: &str) -> Option<String> {
        self.noticed.notify_one();
        let action = self.when_asked.lock().unwrap().take();
        if let Some(action) = action {
            action();
        }
        match self.answers {
            Answers::Yes | Answers::ItIsNoSecret => Some("To Sam".to_owned()),
            Answers::No => None,
            Answers::Never => pending().await,
        }
    }

    async fn hand_over(&self, request: &str, _perhaps: bool) -> HandedBack {
        self.handed_over.lock().unwrap().push(request.to_owned());
        self.noticed.notify_one();
        let action = self.when_asked.lock().unwrap().take();
        if let Some(action) = action {
            action();
        }
        match self.answers {
            Answers::Yes => HandedBack::Done,
            Answers::No => HandedBack::No,
            Answers::ItIsNoSecret => HandedBack::Answer("To Sam".to_owned()),
            Answers::Never => pending().await,
        }
    }

    async fn may_spend(&self) -> bool {
        match &mut *self.spends.lock().unwrap() {
            Some(0) => false,
            Some(times) => {
                *times -= 1;
                true
            }
            None => true,
        }
    }

    fn tell(&self, event: Event) {
        let shown = matches!(event, Event::Step(_));
        let their_turn = event == Event::YourTurn;
        self.events().push(event);
        self.noticed.notify_one();
        if their_turn && let Some(action) = &mut *self.when_it_is_their_turn.lock().unwrap() {
            action();
        }
        if shown {
            let action = self.when_shown.lock().unwrap().take();
            if let Some(action) = action {
                action();
            }
        }
    }
}
