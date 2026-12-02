# The Assistant (AI help for Staff)

The Assistant Module answers Staff questions in the back office, in Thai. Phase P1 (this guide) answers "how do I …" from help articles and reads no Student data. See ADR-0012 for why it works this way.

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

## Test it

`harpseal_testing::ScriptedModel` answers from a script (`.tool(name, args)`, `.text(..)`, `.fail()`) and records every request. `crates/harpseal-testing/tests/assistant_eval.json` holds Thai questions and the first tool call a good model makes. To score real models (a few cents):

```sh
WORKERS_AI_ACCOUNT_ID=… WORKERS_AI_TOKEN=… \
cargo test -p harpseal-testing --test assistant_eval -- --ignored --nocapture
```
