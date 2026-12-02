use serde_json::json;

use super::*;
use crate::modules::assistant::model::ToolSpec;

#[test]
fn openai_shape_with_string_arguments() {
    let body = json!({
        "choices": [{ "message": {
            "content": null,
            "tool_calls": [{ "id": "c1", "type": "function",
                "function": { "name": "read_help", "arguments": "{\"id\":\"roster\"}" } }]
        }}],
        "usage": { "prompt_tokens": 1200, "completion_tokens": 30 }
    });
    let r = parse_reply(DEFAULT_MODEL, &body).unwrap();
    assert_eq!(r.text, "");
    assert_eq!(
        r.tool_calls,
        vec![ToolCall::new("c1", "read_help", json!({"id": "roster"}))]
    );
    assert_eq!(r.usage, Usage::new(1200, 30));
    assert_eq!(r.cost_micro_usd, 120 + 9);
}

#[test]
fn cloudflare_envelope_and_object_arguments() {
    let body = json!({ "success": true, "result": {
        "choices": [{ "message": { "content": "สวัสดีครับ",
            "tool_calls": [{ "function": { "name": "search_help", "arguments": {"query": "นำเข้า"} } }] } }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 2 }
    }});
    let r = parse_reply(DEFAULT_FALLBACK, &body).unwrap();
    assert_eq!(r.text, "สวัสดีครับ");
    assert_eq!(r.tool_calls[0].id, "call_0");
    assert_eq!(r.tool_calls[0].arguments, json!({"query": "นำเข้า"}));
    assert_eq!(r.model, DEFAULT_FALLBACK);
}

#[test]
fn native_shape() {
    let body = json!({ "result": { "response": "ตอบ", "tool_calls": [
        { "name": "read_help", "arguments": {"id": "x"} }, { "name": "" } ] } });
    let r = parse_reply("@cf/other/model", &body).unwrap();
    assert_eq!(r.text, "ตอบ");
    assert_eq!(r.tool_calls.len(), 1, "a call without a name is dropped");
    assert_eq!(r.usage, Usage::default());
}

#[test]
fn bad_arguments_read_as_empty_object() {
    let body = json!({ "choices": [{ "message": { "tool_calls": [
        { "id": "a", "function": { "name": "t", "arguments": "not json" } } ] } }] });
    let r = parse_reply(DEFAULT_MODEL, &body).unwrap();
    assert_eq!(r.tool_calls[0].arguments, json!({}));
}

#[test]
fn no_answer_is_an_error() {
    assert!(parse_reply(DEFAULT_MODEL, &json!({ "errors": [] })).is_err());
}

#[test]
fn request_body_is_chat_completions() {
    let call = ToolCall::new("c1", "read_help", json!({"id": "a"}));
    let req = ChatRequest::new(
        vec![
            ChatMessage::new(Role::System, "sys"),
            ChatMessage::new(Role::User, "ถาม"),
            ChatMessage::calls("", vec![call]),
            ChatMessage::tool_result("c1", "{\"ok\":true}"),
        ],
        vec![ToolSpec::new(
            "read_help",
            "Reads",
            json!({"type": "object"}),
        )],
        900,
    );
    let b = request_body(DEFAULT_MODEL, &req);
    assert_eq!(b["model"], DEFAULT_MODEL);
    assert_eq!(b["max_tokens"], 900);
    assert_eq!(b["tool_choice"], "auto");
    assert_eq!(b["tools"][0]["type"], "function");
    assert_eq!(b["tools"][0]["function"]["name"], "read_help");
    assert_eq!(
        b["messages"][2]["tool_calls"][0]["function"]["arguments"],
        "{\"id\":\"a\"}"
    );
    assert_eq!(b["messages"][3]["role"], "tool");
    assert_eq!(b["messages"][3]["tool_call_id"], "c1");
    let none = request_body(DEFAULT_MODEL, &ChatRequest::new(vec![], vec![], 10));
    assert!(none.get("tools").is_none() && none.get("tool_choice").is_none());
}

#[test]
fn unknown_models_are_priced_high() {
    assert_eq!(price_of("@cf/x/y"), UNKNOWN_PRICE);
    assert_eq!(price_of(DEFAULT_MODEL), Price::new(100_000, 300_000));
}
