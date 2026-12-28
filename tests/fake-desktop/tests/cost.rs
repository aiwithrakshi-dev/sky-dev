//! What the model reads for whole tasks on a crowded page, counted without a provider.

#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::{
    env,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use serde_json::json;
use sky_core::{
    Agent, Asks, Caution, Desktop, Hands, Manner, Mode, Move, Observation, Outcome, Pace, Session,
    Settings, Shot, StepReport,
};
use sky_fake_desktop::{Answers, FakePerson, Script, ScriptedDecider, ScriptedPlanner, call};
use sky_platform::{Display, Element, Frame, PlatformError, Rect, WindowContents, WindowId};
use sky_providers::{Input, Request, Turn};

const SCREEN: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 1280.0,
    height: 720.0,
};
/// What a picture of this size costs: one token for each 28 by 28 pixels.
/// <https://platform.claude.com/docs/en/build-with-claude/vision>
const PICTURE: usize = 46 * 26;
/// Dollars for a million tokens of Claude Sonnet 4.6: new ones, ones that are kept for the
/// next request, and ones that were kept.
const PRICES: [f64; 3] = [3.0, 3.75, 0.3];

/// A page of a shop or a mailbox. It looks different after every step.
#[derive(Default)]
struct CrowdedPage(AtomicU32);

#[async_trait::async_trait]
impl Desktop for CrowdedPage {
    async fn observe(&self) -> Result<Observation, PlatformError> {
        let step = self.0.load(Ordering::Relaxed);
        let pixels: Vec<u8> = (0..720_u32)
            .flat_map(|y| (0..1280_u32).map(move |x| (x, y)))
            .flat_map(|(x, y)| [((x / 80 + y / 60 + step) % 5 * 60) as u8; 4])
            .collect();
        let display = Display {
            id: 1,
            name: "Display 1".into(),
            bounds: SCREEN,
            scale: 1.0,
            primary: true,
        };
        let frame = Frame::from_bgra(display, 1280, 720, 1280 * 4, &pixels)?;
        let elements = (1..=160)
            .map(|id| Element {
                id,
                role: ["button", "link", "text", "list item"][id as usize % 4],
                label: format!("Entry {id} of page {step}, as long as they are in a shop"),
                value: None,
                on: None,
                bounds: Rect::new(
                    f64::from(id % 40) * 30.0,
                    f64::from(id / 40) * 90.0,
                    20.0,
                    20.0,
                ),
                enabled: true,
                focused: false,
                secure: false,
            })
            .collect();
        Ok(Observation {
            shots: vec![Shot::new(1, &frame, 1280, 80)?],
            window: Some(WindowContents {
                app: "Chrome".into(),
                title: format!("Page {step}"),
                elements,
                ..WindowContents::withheld(WindowId(1), "Chrome".into())
            }),
            ..Observation::default()
        })
    }

    async fn point_out(&self, _: &StepReport) {}
}

#[async_trait::async_trait]
impl Hands for CrowdedPage {
    async fn act(&self, _: &Move) -> Result<(), PlatformError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

/// One piece of a request, and how many tokens it has.
type Piece = (String, usize);

fn piece(input: &Input) -> Piece {
    match input {
        Input::Text(text) => (text.clone(), text.len() / 4),
        Input::Jpeg(bytes) => (format!("{bytes:?}"), PICTURE),
    }
}

/// Everything that a request holds, and how much of it is kept for the next one.
fn pieces(request: &Request) -> (Vec<Piece>, usize) {
    let tools: String = (request.tools.iter())
        .map(|tool| format!("{}{}{}", tool.name, tool.description, tool.schema))
        .collect();
    let beginning = format!("{tools}{}", request.system);
    let mut pieces = vec![(beginning.clone(), beginning.len() / 4)];
    let mut kept = 1;
    for turn in &request.turns {
        match turn {
            Turn::User(content) => pieces.extend(content.iter().map(piece)),
            Turn::ToolResults(results) => {
                pieces.extend(results.iter().flat_map(|it| &it.content).map(piece));
            }
            Turn::Model(reply) => {
                let text = format!("{}{:?}", reply.text, reply.calls);
                pieces.push((text.clone(), text.len() / 4));
                kept = pieces.len();
            }
        }
    }
    // Up to 0.15 everything was kept, also what is left out now.
    if env::var_os("SKY_KEEPS_ALL").is_some() {
        kept = pieces.len();
    }
    (pieces, kept)
}

struct Spent {
    requests: usize,
    tokens: usize,
    dollars: f64,
}

fn count(requests: &[Request]) -> Spent {
    let mut before: Vec<Vec<String>> = Vec::new();
    let mut spent = Spent {
        requests: requests.len(),
        tokens: 0,
        dollars: 0.0,
    };
    for request in requests {
        let (pieces, kept) = pieces(request);
        let texts: Vec<String> = pieces.iter().map(|(text, _)| text.clone()).collect();
        let read = (before.iter())
            .filter(|known| texts.starts_with(known))
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        let sum = |pieces: &[Piece]| pieces.iter().map(|(_, tokens)| tokens).sum::<usize>();
        let (old, written, new) = (
            sum(&pieces[..read]),
            sum(&pieces[read..kept.max(read)]),
            sum(&pieces[kept.max(read)..]),
        );
        spent.tokens += old + written + new;
        for (tokens, price) in [new, written, old].into_iter().zip(PRICES) {
            spent.dollars += tokens as f64 * price / 1e6;
        }
        before.push(texts[..kept].to_vec());
    }
    spent
}

async fn run(steps: u32) -> Vec<Request> {
    let clicks = (0..steps).map(|step| {
        // Something else every time, or it would be stuck.
        let id = step * 8 + 1;
        call("click", json!({ "element_id": id }))
    });
    let script: Vec<Script> = clicks
        .chain([call("done", json!({ "summary": "Done." }))])
        .collect();
    let planner = Arc::new(ScriptedPlanner::new(script));
    let page = Arc::new(CrowdedPage::default());
    let agent = Agent {
        planner: planner.clone(),
        decider: Arc::new(ScriptedDecider::new(Some("none"))),
        desktop: page.clone(),
        person: Arc::new(FakePerson::new(Answers::Yes)),
        mode: Mode::Control(page),
        settings: Settings {
            planner_model: "planner".into(),
            decider_model: "decider".into(),
            most_steps: 40,
            most_time: Duration::from_secs(600),
            time_to_confirm: Duration::from_secs(1),
            patience: Duration::from_secs(10),
            caution: Caution::Never,
            asks: Asks::default(),
            pace: Pace::Normal,
            instructions: String::new(),
            manner: Manner::default(),
            only_app: None,
        },
    };
    let outcome = agent
        .run("Open the settings of the shop", &Session::default())
        .await;
    assert_eq!(outcome, Outcome::Finished("Done.".into()));
    planner.requests().clone()
}

/// The five longest tasks in the log of one user had so many steps.
const TASKS: [u32; 5] = [13, 9, 4, 4, 1];

#[tokio::test]
async fn a_task_does_not_pay_again_for_what_is_out_of_date() {
    let (mut tokens, mut dollars) = (0, 0.0);
    for steps in TASKS {
        let requests = run(steps).await;
        let spent = count(&requests);
        println!(
            "{steps:2} steps: {:2} requests, {:6} tokens, ${:.4}",
            spent.requests, spent.tokens, spent.dollars
        );
        tokens += spent.tokens;
        dollars += spent.dollars;
        if env::var_os("SKY_KEEPS_ALL").is_some() {
            continue;
        }
        // One picture and one list in each request, however long the task is.
        for request in &requests {
            let (pieces, _) = pieces(request);
            let has = |what: &str| {
                pieces
                    .iter()
                    .filter(|(text, _)| text.contains(what))
                    .count()
            };
            let pictures = pieces
                .iter()
                .filter(|(_, tokens)| *tokens == PICTURE)
                .count();
            assert_eq!((pictures, has("Its controls:")), (1, 1));
        }
        let first = count(&requests[..1]).tokens;
        assert!(spent.tokens < (first + 1200) * spent.requests);
    }
    println!("together: {tokens} tokens, ${dollars:.4}");
}
