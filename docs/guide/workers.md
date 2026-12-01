# Deploying to Cloudflare Workers

Back to the [README](https://github.com/Winter-wub/student-care-platform#readme).

Workers Paid is required (Free's 10 ms CPU fails logins and imports). The
build needs `worker-build` (`cargo install worker-build`) and binaryen's
`wasm-opt` (`brew install binaryen`); `wrangler.toml`'s `[build]` command runs
`worker-build --profile wasm-release --no-opt`, then `wasm-opt -Oz`.

Locally, with no Cloudflare account (D1 is simulated by miniflare):

```sh
cd deployments/example/worker
cp .dev.vars.example .dev.vars                  # git-ignored; placeholders
npx wrangler@4 dev --local                       # http://localhost:8787/notice
curl 'http://localhost:8787/__scheduled?cron=*+*+*+*+*'   # with --test-scheduled: runs one tick
```

The first request in an isolate builds the Deployment and applies its
migrations to D1; later requests reuse it. A Cron Trigger (`* * * * *`, UTC)
calls `Deployment::tick` at the trigger's scheduled time. `job.max_attempts`
counts retries: the default 3 means up to 4 runs, retried after 1, 5 and 30
minutes. A Job whose runtime died mid-run (CPU limit, trap) is re-claimed when
its 15-minute lock expires, while it has retries left, and is marked failed
(`lock expired`) otherwise.

Webhooks are answered 200 once the call is verified and its events are
claimed; the handling runs after the response under `ctx.wait_until` (#97),
so pass the `Context` of `#[event(fetch)]` to
`harpseal_runtime_cloudflare::fetch`. That work still counts against the
invocation's CPU limit and `waitUntil` window (about 30 seconds after the
response). An event for a chat account whose earlier event this isolate is
still handling waits for it, under its own request's `wait_until`. Time
spent waiting eats into LINE's reply token (about a minute), so a backlog
turns Replies into metered Pushes (Quota). Handling cut off by a limit
keeps an unfinished claim, which the next Cron tick logs as `inbound.lost`.

A preview on your own account:

```sh
cd deployments/example/worker
npx wrangler@4 d1 create harpseal-example            # paste database_id into wrangler.toml
npx wrangler@4 secret put RESEND_API_KEY              # optional: without it every email send fails
npx wrangler@4 secret put LINE_CHANNEL_SECRET         # and LINE_ACCESS_TOKEN, LINE_LIFF_ID,
                                                      # TELEGRAM_BOT_TOKEN, TELEGRAM_WEBHOOK_SECRET,
                                                      # TELEGRAM_WEB_APP_URL when the Channels are set up
npx wrangler@4 r2 bucket create harpseal-example-files   # optional: then uncomment [[r2_buckets]]
npx wrangler@4 deploy
curl https://harpseal-example.<subdomain>.workers.dev/notice
```

### The first Administrator on D1

`harpseal staff create --admin` writes to the native SQLite only. For a D1
database, the Deployment's own native `harpseal` binary writes the SQL
instead, and wrangler runs it once:

1. Deploy the Worker and open any page once (`curl .../notice`): the first
   request applies the migrations and the `[roles]` seed to D1.
2. Build the native binary from the same commit as the deployed Worker (so
   the Administrator Role gets the same declared Permissions) and write the
   file. It touches no database, so point `HARPSEAL_DB` at `:memory:`; the
   Deployment still needs its usual environment to build (the example wants
   `LINE_LIFF_ID` and `TELEGRAM_WEB_APP_URL`; placeholders are fine, nothing
   is sent):

   ```sh
   HARPSEAL_DB=:memory: cargo run -p harpseal-example-native --bin harpseal -- \
       staff bootstrap-sql --email admin@sealbay.example --out first-admin.sql
   ## wrote first-admin.sql (first Administrator admin@sealbay.example, staff id 0190...); run it once with ...
   ## temporary password (shown once, change it at first sign-in): 839c9e-c8b47a-1015c8-ad0fe8
   ```

   `--name NAME` sets the display name (the email's local part otherwise);
   `--password-stdin` reads a password of at least 12 characters instead
   (it is then not temporary). `--password` is refused: it would end up in
   shell history. The file is new (an existing one is never overwritten),
   readable by its owner only, and holds the Argon2id hash, never the
   password.
3. Run it against the remote database, then delete it:

   ```sh
   npx wrangler@4 d1 execute <database> --remote --file first-admin.sql
   rm first-admin.sql
   ```

4. Check it took, then sign in at `/admin/login` with the temporary password
   and set a new one:

   ```sh
   npx wrangler@4 d1 execute <database> --remote --command \
       "SELECT s.email, r.name FROM staff s JOIN staff_role sr ON sr.staff_id = s.id JOIN role r ON r.id = sr.role_id"
   ```

The SQL is single-use: every statement is guarded, so it does nothing once
any Staff member exists (run twice, or a second file for someone else),
and reports no error either; the check in step 4 is how you know. An
`Administrator` Role seeded from `[roles]` is kept as the TOML has it;
otherwise the Role is created with every declared Permission. Both writes
are in the audit log as the system (`staff.create`, `role.create`,
request id `cli`). After that, further Staff are created by the
Administrator in the back office.

Bindings the runtime reads (`CloudflareSettings`): D1 `DB`, R2 `FILES`
(optional: without it file operations answer an error naming the binding),
secret `RESEND_API_KEY`, var `EMAIL_FROM` (set in `wrangler.toml`), and the
optional var `EMAIL_REPLY_TO`: one plain email address, sent as Resend's
`reply_to` on every email (OTP, reminders, notices). Unset or empty sends no
header; a value that is not an email address makes the Worker refuse to start.

The Worker registers LINE and Telegram only: no Fake Channel, and it does not
read `FAKE_SECRET` (#133). The Fake Channel never belongs in production
([Channels guide](channels.md#the-fake-channel-never-belongs-in-production)).
A hosted demo that must take Fake traffic opts in explicitly:

```sh
npx wrangler@4 secret put FAKE_SECRET    # at least 16 characters, not change-me: openssl rand -hex 16
# wrangler.toml [vars]: HARPSEAL_FAKE_DEMO = "1"
```

Any value other than `"1"` or unset (`"0"` and empty are off too) refuses to
start, so a typo never turns the demo on or off silently. With
`HARPSEAL_FAKE_DEMO = "1"` the Worker registers the Fake Channel and is
built in dev mode (`DeploymentBuilder::dev(true)`), so the Fake Channel takes
traffic and Staff see it. It refuses to start with a weaker `FAKE_SECRET`, and
whoever holds the secret can sign in as any Student who links over it. Use it
only on a demo database with fictional Students; remove the variable to turn
it off.
`Date.now()` is frozen while a request computes, so never measure durations
with the Clock there; use `wrangler tail`.
