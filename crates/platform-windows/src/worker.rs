//! A thread that owns objects which must stay on one thread, and keeps a hung
//! app from hanging Sky-Dev.

use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use ::windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use sky_platform::{PlatformError, Result};

type Job<S> = Box<dyn FnOnce(&mut S) + Send>;

pub struct Worker<S> {
    name: &'static str,
    jobs: Sender<Job<S>>,
}

impl<S: Default + 'static> Worker<S> {
    /// `name` starts the sentence shown when a job takes too long.
    pub fn start(name: &'static str) -> Self {
        let (jobs, inbox) = mpsc::channel::<Job<S>>();
        thread::spawn(move || {
            // SAFETY: called once, first, on a thread nothing else uses. COM
            // stays loaded until the thread ends with the app.
            let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if started.is_err() {
                tracing::error!(%started, name, "could not start COM");
            }
            let mut state = S::default();
            for job in inbox {
                job(&mut state);
            }
        });
        Self { name, jobs }
    }

    pub fn run<R: Send + 'static>(
        &self,
        timeout: Duration,
        job: impl FnOnce(&mut S) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        let stopped = || PlatformError::system(self.name, "it stopped unexpectedly");
        let (reply, result) = mpsc::sync_channel(1);
        self.jobs
            .send(Box::new(move |state| {
                // Nobody listens any more if the job took too long.
                let _ = reply.send(job(state));
            }))
            .map_err(|_| stopped())?;
        result.recv_timeout(timeout).map_err(|error| match error {
            RecvTimeoutError::Timeout => PlatformError::TimedOut(self.name),
            RecvTimeoutError::Disconnected => stopped(),
        })?
    }
}
