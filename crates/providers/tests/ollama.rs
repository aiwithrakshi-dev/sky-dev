//! Uses a real Ollama server on this computer:
//!
//! ```sh
//! ollama pull qwen3:0.6b
//! cargo test -p sky-providers --test ollama -- --ignored --nocapture
//! ```

// A crash is how a test fails.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use serde_json::json;
use sky_providers::{
    CancellationToken, Client, Decider, Input, Planner, ProviderId, Question, Request, Stop, Tool,
    Turn,
};

const MODEL: &str = "qwen3:0.6b";

#[tokio::test]
#[ignore = "needs Ollama"]
async fn a_real_server_lists_models_decides_and_calls_tools() {
    let address = "http://localhost:11434/v1";
    let client = Client::new(ProviderId::Compatible, None, Some(address)).unwrap();
    let cancel = CancellationToken::new();

    let models = client.models(&cancel).await.unwrap();
    println!(
        "models: {:?}",
        models.iter().map(|m| &m.id).collect::<Vec<_>>()
    );
    assert!(models.iter().any(|model| model.id == MODEL));

    let question = Question {
        instructions: "Answer with JSON.".into(),
        facts: "Is fire hot?".into(),
        answers: vec!["yes", "no"],
    };
    let decision = client.decide(MODEL, &question, &cancel).await.unwrap();
    println!("decision: {decision:?}");
    assert!(decision.usage.output > 0);

    let request = Request {
        model: MODEL.into(),
        system: "Use the tool to answer.".into(),
        turns: vec![Turn::User(vec![Input::Text(
            "What is the weather in Paris?".into(),
        )])],
        tools: vec![Tool {
            name: "get_weather",
            description: "Gets the weather in a city",
            schema: json!({
                "type": "object",
                "properties": { "city": { "type": "string" } },
                "required": ["city"],
            }),
        }],
        answer_schema: None,
        max_tokens: 2000,
    };
    let reply = client.plan(&request, &|_| {}, &cancel).await.unwrap();
    println!(
        "reply: {:?} {:?} {:?}",
        reply.stop, reply.calls, reply.usage
    );
    assert_eq!(reply.stop, Stop::CallsTools);
    assert_eq!(reply.calls[0].name, "get_weather");
}
