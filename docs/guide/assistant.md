# The Assistant (AI help for Staff)

The Assistant Module answers Staff questions in the back office, in Thai. Phase P1 answers "how do I …" from help articles. Phase P2 reads and summarises data through data tools, once an Administrator turns them on. See ADR-0012 for why it works this way.

## Add it to a Deployment

```rust
use harpseal::modules::assistant::WorkersAiConfig;

// `get` reads the environment natively, Worker secrets and vars on Workers.
let ai = WorkersAiConfig::from_lookup(&get);
builder.module(ai.assistant(services.http.clone()))
```

| Variable | Kind | What |
|---|---|---|
| `WORKERS_AI_ACCOUNT_ID` | secret | The Cloudflare account that runs the model |
| `WORKERS_AI_TOKEN` | secret | An API token with Workers AI Read and Edit, nothing else |
| `WORKERS_AI_MODEL` | var | Main model; empty for `@cf/google/gemma-4-26b-a4b-it` |
| `WORKERS_AI_FALLBACK_MODEL` | var | Tried once when the main model fails; empty for `@cf/zai-org/glm-4.7-flash`, `none` for none |

Without the account id and the token, the Module is registered and every page says it is not connected. Nothing is sent anywhere.

Grant `assistant.use` to the Roles that may ask, and `assistant.manage` to those who turn it on and see its usage (Administrators).

## Turn it on

On `/admin/settings` (needs `assistant.manage`):

- **เปิดผู้ช่วย AI** (`assistant.enabled`), off by default. When on, Staff holding `assistant.use` see the "ถามผู้ช่วย AI" dock at the bottom right of every back-office page, plus the page `/admin/assistant`.
- **Monthly cap in US dollars** (`assistant.monthly_cap_usd`, default 5). The cost of each call comes from its token usage at the model's price. When this UTC month's cost reaches the cap, the Assistant stops until the next month. Set a budget alert in Cloudflare as well.
- **Questions per Staff member per 24 hours** (`assistant.daily_per_staff`, default 50).
- **Days a conversation is kept** (`assistant.retention_days`, default 30). A daily Job deletes conversations older than that. Call rows keep no text and are kept 400 days for the usage figures.

Before their first question, each Staff member accepts a notice of what is sent to the model.

## Help articles

The model gets a table of contents of the articles the asking Staff member may see, and two tools: `search_help` (trigram search, which works on Thai) and `read_help`. It is told to answer only from what it reads. The articles come from:

- the Core: the pages every Deployment has (`core.*`);
- the registry: a map of the pages the Staff member may open (`core.pages`), and one article per upload that declares its columns (`upload.*`);
- any Module, through `ModuleRegistrar::help_article`:

```rust
r.help_article(
    HelpArticle::new("lessons.fees-import", "นำเข้าไฟล์ค่าธรรมเนียม", "- เปิดเมนู…\n- …")
        .summary("อัปโหลดไฟล์ยอดค้างชำระของภาคเรียน")
        .path("/admin/fees")
        .permission("fees.import"),
);
```

`build()` refuses an id used twice or not made of `a-z`, `0-9`, `.`, `_` and `-` (at most 64 bytes). It also refuses an empty title or body, a path outside `/admin` and an undeclared Permission (`BuildError::InvalidHelpArticle`).

## Data tools (P2)

With **ให้ผู้ช่วย AI อ่านและสรุปข้อมูลในระบบ** (`assistant.data_enabled`, off by default) on, the model is also offered the data tools whose Permission the asking Staff member holds. The Core has these tools:

| Tool | Permission | What it reads |
|---|---|---|
| `count_students` | `kernel.student.view` | Counts by a `[roster]` attribute or by Link, filtered by attribute values |
| `find_students` | `kernel.student.view` | The Students list's search: at most 20, with attributes and Links |
| `students_missing_data` | `kernel.student.view` | The "missing data" filter of the Students list |
| `list_announcements` | `announcements.view` | The latest announcements, reach and acknowledgement rate |
| `announcement_acks` | `announcements.view` | One announcement's rate and who has not acknowledged |

A Module adds its own:

```rust
use harpseal::modules::assistant::{AssistantTool, ToolContext, ToolHandler, ToolOutput, ToolTable};

struct Owing;

#[async_trait::async_trait]
impl ToolHandler for Owing {
    async fn call(&self, cx: &ToolContext, args: &serde_json::Value) -> harpseal::Result<ToolOutput> {
        let rows = my_module::owing(&cx.services, /* checked args */).await?;
        let for_model = serde_json::json!({
            "total": rows.len(),
            "students": rows.iter().take(20).map(|r| cx.alias(&r.code, &r.name)).collect::<Vec<_>>(),
        });
        let table = ToolTable::new(vec!["รหัส".into(), "ชื่อ".into()],
            rows.iter().map(|r| vec![r.code.clone(), r.name.clone()]).collect());
        Ok(ToolOutput::new(for_model, "อ่านรายการค้างชำระ").table(table).link("เปิดหน้าค้างชำระ", "/admin/fees/owing"))
    }
}

r.assistant_tool(AssistantTool::new("fees_owing", "fees.view", "Students who still owe …",
    serde_json::json!({"type": "object", "properties": {}, "additionalProperties": false}), Owing));
```

What the Core guarantees around a tool:

- **The Permission is checked twice**: when tools are offered, and again before a call runs. A `ToolContext` exists only after the check.
- **Pseudonyms.** With **ใช้ชื่อแทนนักศึกษาเมื่อส่งให้โมเดล** (`assistant.pseudonymize`, on by default), `cx.alias(code, name)` answers `S1`, `S2`, …, stable within a conversation. The answer Staff read gets `name (code)` put back. Turned off, it answers `name (code)`.
- **The table never reaches the model.** The server draws it under the step (at most `MAX_TABLE_ROWS`, 50 rows), with the link to the full page. Keep `for_model` to counts, totals and aliases: past `MAX_MODEL_CHARS` (6,000 characters) the model reads "ask with narrower filters" instead.
- **Audit.** Every call writes an `assistant.read` audit row: the tool, its arguments, the rows it returned and the conversation.
- Handlers read through the Module's own functions with arguments they check. The model never writes SQL.

## Test it

`harpseal_testing::ScriptedModel` answers from a script (`.tool(name, args)`, `.text(..)`, `.fail()`) and records every request. `crates/harpseal-testing/tests/assistant_eval.json` holds Thai questions and the first tool call a good model makes. To score real models (a few cents):

```sh
WORKERS_AI_ACCOUNT_ID=… WORKERS_AI_TOKEN=… \
cargo test -p harpseal-testing --test assistant_eval -- --ignored --nocapture
```
