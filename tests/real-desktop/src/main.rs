//! Does everyday tasks in the real apps of this computer: `real-desktop FOLDER`.
//! It takes over the mouse and keyboard, and is meant for a test machine.
//!
//! Everything is what the app uses, except the model, which follows a script,
//! and the user, who always gives the same answer. Pictures of failed tasks go
//! to FOLDER.

#![cfg(any(windows, target_os = "macos"))]
// A crash is how a test fails, and the output is what this is for.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

mod guide;
mod page;
mod privacy;
mod tasks;

use std::{
    path::{Path, PathBuf},
    process::exit,
    sync::{Arc, Mutex},
    time::Duration,
};

use sky_core::{
    Access, Agent, Asks, BackgroundHands, Caution, ControlHands, Desktop, HandedOver, Manner, Mode,
    Observation, Outcome, Pace, Secrets, Session, Settings, StepReport, look_at_focus,
    look_at_screen, look_at_window,
};
use sky_fake_desktop::{FakePerson, ScriptedDecider, ScriptedPlanner};
use sky_platform::{Platform, PlatformError, Point, WindowContents};

use tasks::{How, Task};

struct RealDesktop {
    platform: Arc<Platform>,
    background: Option<Arc<BackgroundHands>>,
    secrets: Arc<Secrets>,
    /// The latest picture, in case the task fails.
    picture: Mutex<Vec<u8>>,
}

#[async_trait::async_trait]
impl Desktop for RealDesktop {
    async fn observe(&self) -> Result<Observation, PlatformError> {
        let (platform, background) = (self.platform.clone(), self.background.clone());
        let secrets = self.secrets.clone();
        let seen = tokio::task::spawn_blocking(move || match background {
            Some(background) if background.in_background() => {
                look_at_window(&platform, &background, &secrets, 1280)
            }
            _ => look_at_screen(&platform, &secrets, 1280),
        })
        .await
        .unwrap()?;
        if let Some(shot) = seen.shots.first() {
            self.picture.lock().unwrap().clone_from(&shot.jpeg);
        }
        Ok(seen)
    }

    async fn what_is_at(&self, at: Point) -> Result<WindowContents, PlatformError> {
        let platform = self.platform.clone();
        tokio::task::spawn_blocking(move || platform.accessibility.read_at(at))
            .await
            .unwrap()
    }

    async fn focus(&self) -> Option<WindowContents> {
        let platform = self.platform.clone();
        tokio::task::spawn_blocking(move || look_at_focus(&platform).window)
            .await
            .unwrap()
    }

    async fn point_out(&self, report: &StepReport) {
        println!("  {}. {}", report.number, report.description);
    }
}

fn main() {
    tracing_subscriber::fmt().without_time().init();
    let folder = PathBuf::from(std::env::args().nth(1).unwrap());
    std::fs::create_dir_all(&folder).unwrap();
    #[cfg(windows)]
    let platform = Arc::new(sky_platform_windows::platform());
    #[cfg(target_os = "macos")]
    let platform = Arc::new(sky_platform_macos::platform());

    let run = move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let failed = runtime.block_on(run_all(&platform, &folder));
        println!("\n{failed} tasks failed");
        exit(i32::from(failed > 0));
    };
    // macOS only tells which apps are open to something that runs as an app.
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
        std::thread::spawn(run);
        let app = NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap());
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.run();
    }
    #[cfg(windows)]
    run();
}

/// Names a task that this machine cannot do without Sky-Dev either. The
/// workflow tries that before.
const IMPOSSIBLE: &str = "SKY_IMPOSSIBLE";

async fn run_all(platform: &Arc<Platform>, folder: &Path) -> usize {
    let impossible = std::env::var(IMPOSSIBLE).unwrap_or_default();
    let mut failed = 0;
    for task in tasks::all(folder) {
        println!("\n=== {}", task.name);
        let name = task.name;
        if name == impossible {
            println!("SKIPPED {name}: this machine cannot do it without Sky-Dev either");
            continue;
        }
        failed += told(name, run_one(platform, folder, task).await);
    }
    type Check = fn(&Platform) -> Result<(), String>;
    let checks: [(&str, Check); 4] = [
        (guide::NAME, guide::check),
        (guide::SEARCH, guide::check_search),
        (privacy::NAME, privacy::check),
        (guide::DESKTOPS, guide::check_desktops),
    ];
    for (name, check) in checks {
        println!("\n=== {name}");
        let platform = platform.clone();
        let checked = tokio::task::spawn_blocking(move || check(&platform));
        failed += told(name, checked.await.unwrap());
    }
    failed
}

/// Returns how many failed: one or none.
fn told(name: &str, result: Result<(), String>) -> usize {
    match result {
        Ok(()) => {
            println!("PASSED {name}");
            0
        }
        Err(problem) => {
            println!("FAILED {name}: {problem}");
            1
        }
    }
}

async fn run_one(platform: &Arc<Platform>, folder: &Path, task: Task) -> Result<(), String> {
    let session = Arc::<Session>::default();
    let access = Arc::new(Access::new(platform.clone(), session.clone()));
    let (mode, background) = match task.how {
        How::Control => (
            Mode::Control(Arc::new(ControlHands::new(access.clone()))),
            None,
        ),
        How::Background => {
            let hands = Arc::new(BackgroundHands::new(access.clone()));
            let mode = Mode::Background {
                hands: hands.clone(),
                control: Some(Arc::new(HandedOver::new(
                    hands.clone(),
                    Arc::new(ControlHands::new(access.clone())),
                ))),
            };
            (mode, Some(hands))
        }
    };
    let planner = Arc::new(ScriptedPlanner::new(task.script));
    let person = Arc::new(FakePerson::new(task.answers));
    let desktop = Arc::new(RealDesktop {
        platform: platform.clone(),
        background,
        secrets: Arc::default(),
        picture: Mutex::default(),
    });
    let agent = Agent {
        planner: planner.clone(),
        decider: Arc::new(ScriptedDecider::new(Some("allow"))),
        desktop: desktop.clone(),
        person: person.clone(),
        mode,
        settings: Settings {
            planner_model: String::new(),
            decider_model: String::new(),
            most_steps: 40,
            most_time: Duration::from_secs(90),
            time_to_confirm: Duration::from_secs(5),
            patience: Duration::from_secs(90),
            // The strictest level, so that every kind of question is tested.
            caution: Caution::Always,
            asks: Asks::default(),
            pace: Pace::Normal,
            instructions: String::new(),
            manner: Manner::default(),
            only_app: None,
        },
    };
    let users = |platform: &Platform| {
        let front = platform
            .apps
            .windows()
            .unwrap()
            .first()
            .map(|window| window.id);
        (platform.input.pointer(), front)
    };
    let before = users(platform);
    let outcome = agent.run(task.name, &session).await;
    let after = users(platform);
    access.let_go().map_err(|error| error.to_string())?;

    let asked: Vec<_> = person
        .confirmations()
        .iter()
        .map(|confirmation| format!("{} ({})", confirmation.step, confirmation.reason))
        .collect();
    for question in &asked {
        println!("  asked: {question}");
    }
    // Counted first: `news` needs the list for itself.
    let requests = planner.requests().len();
    let news: Vec<_> = (0..requests)
        .map(|request| planner.news(request).0)
        .collect();
    let result = if !matches!(outcome, Outcome::Finished(_)) {
        Err(format!("it ended with {outcome:?}"))
    } else if let Some(problem) = news.iter().find_map(|news| {
        news.lines()
            .find(|line| line.starts_with("Not done") && !task.may_refuse)
    }) {
        Err(problem.to_owned())
    } else if matches!(task.how, How::Background) && before != after {
        Err(format!(
            "it disturbed the user: {before:?} became {after:?}"
        ))
    } else if asked.len() != task.asks {
        Err(format!("it asked {} times", asked.len()))
    } else {
        (task.check)(&news.join("\n"))
    };
    if result.is_err() {
        println!("--- the last thing the model saw:");
        println!("{}", news.last().map_or("", String::as_str));
        let file = folder.join(format!("{}.jpg", task.name.replace([' ', '/'], "-")));
        std::fs::write(file, &*desktop.picture.lock().unwrap()).unwrap();
    }
    result
}
