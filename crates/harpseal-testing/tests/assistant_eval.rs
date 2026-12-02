//! The Assistant's Thai eval set (`assistant_eval.json`): questions Staff
//! ask and the first tool call a good model makes.
//!
//! `cargo test` checks the set itself against the real prompt (every
//! expected article is in the table of contents a Staff member holding
//! every Permission sees). With Workers AI credentials it also scores real
//! models (ignored by default; it spends a few cents):
//!
//! ```sh
//! WORKERS_AI_ACCOUNT_ID=… WORKERS_AI_TOKEN=… \
//! WORKERS_AI_EVAL_MODELS="@cf/google/gemma-4-26b-a4b-it,@cf/zai-org/glm-4.7-flash" \
//! cargo test -p harpseal-testing --test assistant_eval -- --ignored --nocapture
//! ```

mod assistant_support;

use std::sync::Arc;

use assistant_support::*;
use harpseal::DeploymentConfig;
use harpseal::modules::announcements::Announcements;
use harpseal::modules::assistant::{
    Assistant, ChatModel, ChatReply, ChatRequest, DEFAULT_FALLBACK, DEFAULT_MODEL, WorkersAi,
};
use harpseal_testing::{Harness, ScriptedModel, urlencode};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
struct Case {
    q: String,
    tool: Option<String>,
    #[serde(default)]
    id: String,
    #[serde(default)]
    keywords: Vec<String>,
}

#[derive(Deserialize)]
struct Set {
    cases: Vec<Case>,
}

fn cases() -> Vec<Case> {
    let set: Set = serde_json::from_str(include_str!("assistant_eval.json")).expect("valid JSON");
    set.cases
}

const EVERYTHING: &str = r#"
name = "Seal Bay University (eval)"
default_locale = "th"
utc_offset = "+07:00"

[roles]
Everything = [
    "assistant.use", "kernel.roster.import", "kernel.student.view", "kernel.student.edit",
    "announcements.view", "announcements.send", "announcements.retract",
    "kernel.staff.manage", "kernel.texts.edit", "kernel.usage.view",
    "kernel.backup.manage", "kernel.audit.view", "kernel.setting.edit",
]

[roster.attributes.year_level]
column = "ชั้นปี"
type = "integer"
label = { th = "ชั้นปี" }
"#;

/// The request the Assistant sends for each case's question.
async fn requests(cases: &[Case]) -> Vec<ChatRequest> {
    let h = Harness::new();
    let model = ScriptedModel::new();
    let d = h
        .builder()
        .config(DeploymentConfig::from_toml(EVERYTHING).unwrap())
        .module(Announcements)
        .module(Assistant::new(model.clone()))
        .build()
        .unwrap();
    let app = h.boot(d).await;
    let ctx = harpseal::RequestCtx::default();
    let d = app.deployment();
    d.save_setting_as_system("assistant.enabled", "1", &ctx)
        .await
        .unwrap();
    d.save_setting_as_system("assistant.daily_per_staff", "500", &ctx)
        .await
        .unwrap();
    d.save_setting_as_system("assistant.data_enabled", "1", &ctx)
        .await
        .unwrap();
    d.save_setting_as_system("assistant.actions_enabled", "1", &ctx)
        .await
        .unwrap();
    h.create_staff("all@sealbay.example", PASSWORD, &["Everything"])
        .await;
    let b = app.browser();
    b.login("all@sealbay.example", PASSWORD).await;
    b.get("/admin/assistant").await;
    b.post("/admin/assistant/notice", "back=%2Fadmin%2Fassistant")
        .await;
    for c in cases {
        model.text("ok");
        let r = hx_post(
            &b,
            "/admin/assistant/ask",
            &format!("q={}&page=%2Fadmin", urlencode(&c.q)),
        )
        .await;
        step(&b, &conv_of(&r.body)).await;
    }
    model.requests()
}

#[tokio::test]
async fn the_set_matches_the_prompt() {
    let cases = cases();
    assert!(cases.len() >= 40, "{} cases", cases.len());
    let reqs = requests(&cases).await;
    assert_eq!(reqs.len(), cases.len());
    let toc = system(&reqs[0]);
    for c in &cases {
        match c.tool.as_deref() {
            Some("read_help") => {
                assert!(
                    toc.contains(&format!("- {}: ", c.id)),
                    "{} not in the prompt",
                    c.id
                );
                assert!(!c.keywords.is_empty(), "{}: keywords for a search", c.q);
            }
            None => {}
            Some(data) => assert!(
                reqs[0].tools.iter().any(|t| t.name == data),
                "{data} is not offered"
            ),
        }
    }
}

/// Whether `reply` makes the first move `c` expects.
fn passes(c: &Case, reply: &ChatReply) -> bool {
    let first = reply.tool_calls.first();
    match (c.tool.as_deref(), first) {
        (None, None) => true,
        (None, Some(_)) | (Some(_), None) => false,
        (Some(_), Some(call)) => match call.name.as_str() {
            "read_help" => call.arguments["id"] == c.id.as_str(),
            "search_help" => {
                let q = call.arguments["query"].as_str().unwrap_or("");
                c.keywords.iter().any(|k| q.contains(k.as_str()))
            }
            name => c.tool.as_deref() == Some(name),
        },
    }
}

#[tokio::test]
#[ignore = "calls Workers AI; needs WORKERS_AI_ACCOUNT_ID and WORKERS_AI_TOKEN"]
async fn score_real_models() {
    let (Ok(account), Ok(token)) = (
        std::env::var("WORKERS_AI_ACCOUNT_ID"),
        std::env::var("WORKERS_AI_TOKEN"),
    ) else {
        eprintln!("no WORKERS_AI_ACCOUNT_ID / WORKERS_AI_TOKEN: nothing to score");
        return;
    };
    let models = std::env::var("WORKERS_AI_EVAL_MODELS")
        .unwrap_or_else(|_| format!("{DEFAULT_MODEL},{DEFAULT_FALLBACK}"));
    let cases = cases();
    let reqs = requests(&cases).await;
    let http = Arc::new(harpseal_runtime_native::ReqwestHttp::new().unwrap());
    for model in models.split(',').map(str::trim).filter(|m| !m.is_empty()) {
        let ai = WorkersAi::new(http.clone(), &account, &token)
            .model(model)
            .fallback(None);
        let (mut pass, mut cost) = (0, 0);
        let mut seconds: Vec<f64> = Vec::new();
        for (c, req) in cases.iter().zip(&reqs) {
            let started = std::time::Instant::now();
            let answer = ai.chat(req).await;
            seconds.push(started.elapsed().as_secs_f64());
            match answer {
                Ok(r) => {
                    cost += r.cost_micro_usd;
                    let ok = passes(c, &r);
                    pass += usize::from(ok);
                    let got: Vec<String> = r
                        .tool_calls
                        .iter()
                        .map(|t| format!("{}({})", t.name, t.arguments))
                        .collect();
                    eprintln!(
                        "{} {} → {:?} {}",
                        if ok { "PASS" } else { "FAIL" },
                        c.q,
                        got,
                        r.text.chars().take(80).collect::<String>()
                    );
                }
                Err(e) => eprintln!("ERR  {} → {e}", c.q),
            }
        }
        eprintln!(
            "== {model}: {pass}/{} passed, ${:.4}",
            cases.len(),
            cost as f64 / 1e6
        );
    }
}
