//! [`WorkersAi`] over the HttpClient port: the Chat Completions request
//! Cloudflare's OpenAI-compatible endpoint takes, the answer read back,
//! the fallback model, and no token in errors or debug output.

use std::sync::Arc;

use harpseal::modules::assistant::{
    ChatMessage, ChatModel, ChatRequest, DEFAULT_FALLBACK, DEFAULT_MODEL, Role, ToolSpec, WorkersAi,
};
use harpseal_testing::RecordingHttp;
use serde_json::{Value, json};

const TOKEN: &str = "cf-token-SEALBAY-secret";

fn ai(http: &RecordingHttp) -> WorkersAi {
    WorkersAi::new(Arc::new(http.clone()), "acct0001", TOKEN)
}

fn request() -> ChatRequest {
    ChatRequest::new(
        vec![
            ChatMessage::new(Role::System, "ตอบเป็นภาษาไทย"),
            ChatMessage::new(Role::User, "นำเข้ารายชื่อยังไง"),
        ],
        vec![ToolSpec::new(
            "read_help",
            "Read an article",
            json!({"type": "object", "properties": {"id": {"type": "string"}}}),
        )],
        800,
    )
}

fn answer(text: &str) -> Vec<u8> {
    json!({
        "choices": [{ "message": { "role": "assistant", "content": text } }],
        "usage": { "prompt_tokens": 2000, "completion_tokens": 100 }
    })
    .to_string()
    .into_bytes()
}

#[tokio::test]
async fn posts_chat_completions_with_the_token() {
    let http = RecordingHttp::default();
    http.respond_with(200, answer("ไปที่หน้านำเข้ารายชื่อ"));
    let r = ai(&http).chat(&request()).await.unwrap();
    assert_eq!(r.text, "ไปที่หน้านำเข้ารายชื่อ");
    assert_eq!(r.model, DEFAULT_MODEL);
    // $0.10 / M in, $0.30 / M out.
    assert_eq!(r.cost_micro_usd, 200 + 30);
    let reqs = http.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(
        reqs[0].uri,
        "https://api.cloudflare.com/client/v4/accounts/acct0001/ai/v1/chat/completions"
    );
    assert_eq!(reqs[0].headers["authorization"], format!("Bearer {TOKEN}"));
    let body: Value = serde_json::from_slice(&reqs[0].body).unwrap();
    assert_eq!(body["model"], DEFAULT_MODEL);
    assert_eq!(body["messages"][1]["content"], "นำเข้ารายชื่อยังไง");
    assert_eq!(body["tools"][0]["function"]["name"], "read_help");
    assert_eq!(body["max_tokens"], 800);
}

#[tokio::test]
async fn the_fallback_takes_over_once() {
    let http = RecordingHttp::default();
    http.respond_with(503, b"{\"errors\":[{\"message\":\"capacity\"}]}".to_vec());
    http.respond_with(200, answer("ตอบจากตัวสำรอง"));
    let r = ai(&http).chat(&request()).await.unwrap();
    assert_eq!(r.model, DEFAULT_FALLBACK);
    let models: Vec<String> = http
        .requests()
        .iter()
        .map(|q| serde_json::from_slice::<Value>(&q.body).unwrap()["model"].to_string())
        .collect();
    assert_eq!(
        models,
        [
            format!("\"{DEFAULT_MODEL}\""),
            format!("\"{DEFAULT_FALLBACK}\"")
        ]
    );
}

#[tokio::test]
async fn errors_never_carry_the_token() {
    let http = RecordingHttp::default();
    http.respond_with(401, b"bad token".to_vec());
    http.respond_with(500, b"down".to_vec());
    let e = ai(&http).chat(&request()).await.unwrap_err().to_string();
    assert!(e.contains("401") && e.contains("500"), "{e}");
    assert!(!e.contains(TOKEN));
    assert!(!format!("{:?}", ai(&http)).contains(TOKEN));
}

#[tokio::test]
async fn no_fallback_when_turned_off_and_another_model() {
    let http = RecordingHttp::default();
    http.respond_with(500, b"down".to_vec());
    let m = ai(&http).model("@cf/openai/gpt-oss-120b").fallback(None);
    assert_eq!(m.id(), "@cf/openai/gpt-oss-120b");
    assert!(m.chat(&request()).await.is_err());
    assert_eq!(http.requests().len(), 1);
}

#[tokio::test]
async fn an_empty_answer_goes_to_the_fallback() {
    // A model that spent its whole answer thinking: no text, no tool call.
    let http = RecordingHttp::default();
    http.respond_with(200, answer(""));
    http.respond_with(200, answer("ตอบจากตัวสำรอง"));
    let r = ai(&http).chat(&request()).await.unwrap();
    assert_eq!(r.model, DEFAULT_FALLBACK);
    assert_eq!(r.text, "ตอบจากตัวสำรอง");
    // Without a fallback it is a failure, never an empty answer.
    let http = RecordingHttp::default();
    http.respond_with(200, answer(""));
    assert!(ai(&http).fallback(None).chat(&request()).await.is_err());
}
