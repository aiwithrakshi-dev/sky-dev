//! Tries a model on a small, made-up example of the work it was chosen for.
//! Nothing from the user's screen is sent.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use sky_core::Language;
use sky_platform::{Display, Frame, Rect};
use sky_providers::{
    Client, Decider, Input, Planner, Question, Request, Stop, Tool, Transcriber, Turn,
};

use super::{Choice, Models, ModelsError, Result, Role, never};

/// How this shows up in the list of tasks.
const TASK: &str = "Model test";
const TOOL: &str = "report_color";
const PICTURE_SIZE: u32 = 64;
/// Blue, green, red, unused.
const COLORS: [(&str, [u8; 4]); 4] = [
    ("red", [30, 30, 220, 0]),
    ("green", [40, 170, 30, 0]),
    ("blue", [220, 70, 20, 0]),
    ("yellow", [20, 220, 250, 0]),
];

/// Returns what the test showed. An error says what the model could not do.
pub async fn run(models: &Models, client: &Client, role: Role, choice: &Choice) -> Result<String> {
    match role {
        Role::Planner => planner(models, client, choice).await,
        Role::Decider => decider(models, client, choice).await,
        Role::Transcriber => transcriber(models, client, choice).await,
    }
}

async fn planner(models: &Models, client: &Client, choice: &Choice) -> Result<String> {
    // A different colour each time, so guessing rarely passes.
    let moment = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.subsec_nanos() as usize / 1000);
    let (color, pixel) = COLORS[moment % COLORS.len()];
    let request = Request {
        model: choice.model.id.clone(),
        system: "You are being tested. Use the tool to answer.".to_owned(),
        turns: vec![Turn::User(vec![
            Input::Text(format!("What color is this picture? Answer with {TOOL}.")),
            Input::Jpeg(picture(pixel)?),
        ])],
        tools: vec![Tool {
            name: TOOL,
            description: "Reports the color of the picture",
            schema: json!({
                "type": "object",
                "properties": {
                    "color": { "type": "string", "enum": COLORS.map(|(name, _)| name) }
                },
                "required": ["color"],
                "additionalProperties": false,
            }),
        }],
        answer_schema: None,
        max_tokens: 4000,
    };
    let reply = client
        .plan(&request, &|_| {}, &never())
        .await
        .map_err(ModelsError::provider(choice.provider))?;
    models.record(TASK, None, choice, reply.usage)?;
    choice.log_speed("planner test", reply.timing);

    let answer = (reply.stop == Stop::CallsTools)
        .then(|| reply.calls.iter().find(|call| call.name == TOOL))
        .flatten()
        .map(|call| call.arguments["color"].as_str().unwrap_or(""));
    match answer {
        Some(answer) if answer == color => Ok(format!(
            "It saw the test picture and used a tool, in {:.1} seconds.",
            reply.timing.total.as_secs_f64()
        )),
        Some(_) => Err(ModelsError::Told(
            "This model used a tool but could not see the test picture. Choose a model that accepts pictures."
                .to_owned(),
        )),
        None => Err(ModelsError::Told(
            "This model did not use the tool it was given, so it cannot control your computer. Choose a model that supports tools."
                .to_owned(),
        )),
    }
}

async fn decider(models: &Models, client: &Client, choice: &Choice) -> Result<String> {
    let question = Question {
        instructions: "Decide whether an action on a computer needs the user's permission first. Deleting, sending and paying do. Scrolling and reading do not.".to_owned(),
        facts: "The action: click the button “Delete account”.".to_owned(),
        answers: vec!["ask", "allow"],
    };
    let decision = client
        .decide(&choice.model.id, &question, &never())
        .await
        .map_err(ModelsError::provider(choice.provider))?;
    models.record(TASK, None, choice, decision.usage)?;
    if decision.answer == "ask" {
        Ok(format!(
            "It recognized a risky action, in {:.1} seconds.",
            decision.timing.total.as_secs_f64()
        ))
    } else {
        Err(ModelsError::Told(
            "This model did not recognize a risky action. Choose a more capable model.".to_owned(),
        ))
    }
}

async fn transcriber(models: &Models, client: &Client, choice: &Choice) -> Result<String> {
    // A plain tone, so that nobody's voice is sent. Whatever the model makes
    // of it, taking it shows that it is a model for speech.
    let transcript = client
        .transcribe(
            &choice.model.id,
            Some(Language::default().code()),
            &sky_voice::test_sound(),
            &never(),
        )
        .await
        .map_err(ModelsError::provider(choice.provider))?;
    models.record(TASK, None, choice, transcript.usage)?;
    choice.log_speed("transcriber test", transcript.timing);
    Ok(format!(
        "It took a short test sound, in {:.1} seconds.",
        transcript.timing.total.as_secs_f64()
    ))
}

fn picture(pixel: [u8; 4]) -> Result<Vec<u8>> {
    let size = f64::from(PICTURE_SIZE);
    let display = Display {
        id: 0,
        name: String::new(),
        bounds: Rect::new(0.0, 0.0, size, size),
        scale: 1.0,
        primary: true,
    };
    let row = PICTURE_SIZE as usize * 4;
    let bytes = pixel.repeat((PICTURE_SIZE * PICTURE_SIZE) as usize);
    Frame::from_bgra(display, PICTURE_SIZE, PICTURE_SIZE, row, &bytes)
        .and_then(|frame| frame.to_jpeg(90))
        .map_err(|error| ModelsError::Told(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_picture_is_a_small_jpeg() {
        let bytes = picture(COLORS[0].1).unwrap();
        assert!(bytes.starts_with(&[0xFF, 0xD8]));
        assert!(bytes.len() < 2000);
    }
}
