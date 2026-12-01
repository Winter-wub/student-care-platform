---
status: accepted
date: 2026-12-01
---

# The Assistant calls an external model, behind a port, off by default

The Core has an Assistant Module that sends Staff questions and back-office help text, and in later phases some Student data, to a language model the Deployment provides. The model sits behind the `ChatModel` trait. The Core's implementation, `WorkersAi`, calls Cloudflare Workers AI's OpenAI-compatible Chat Completions endpoint through the `HttpClient` port. A Deployment on Cloudflare then keeps the data inside the account that already holds its D1 database and R2 files, and the same code runs natively (dev, tests, demos). The account id and API token are secrets read like the Channel secrets, never from TOML. Without them the Module is registered but says it is not connected.

The Assistant is off (`assistant.enabled = 0`) until an Administrator turns it on, and Staff accept a notice of what is sent before their first question. One model call runs per HTTP request (a "step"); the page asks for the next step until the answer comes. This keeps Worker requests short, shows progress without a streaming port, and makes a double submit harmless: a compare-and-set on the conversation's step counter.

The model reads only what tools hand it, and tools are filtered by the asking Staff member's Permissions on the server, at every call. The model never writes SQL. Its text is rendered as escaped markup with links only to `/admin` paths and no images, so an answer cannot load or leak anything. A monthly cost cap (from each call's token usage and the model's price) stops model calls; a per-Staff daily limit stops questions.

We rejected a hosted LLM API outside the Deployment's cloud account as the default (the owner chose Workers AI, 1 Dec 2026: data stays in Cloudflare, billed with the rest). A Worker `AI` binding would avoid the token, but it is Workers-only and would need a second implementation for the native runtime, so it can come later as another `ChatModel`. We also rejected token streaming, which needs a streaming `HttpClient` port and streaming bodies in both runtimes, more than the feature needs, and vector search: the help articles are few, so a table of contents in the prompt plus a trigram search (Thai has no spaces between words) is enough.

## Consequences

- A Deployment that adds the Module and sets no secret sends nothing anywhere.
- Changing provider means writing another `ChatModel`; prompts and tools do not change.
- Phase P1 sends no Student data. Phase P2 (data tools) is off until `assistant.data_enabled`; it names Students to the model by pseudonym (`S1`, …) unless `assistant.pseudonymize` is turned off, draws tables on the server, and audits each read as `assistant.read`. Phase P3 (actions, off until `assistant.actions_enabled`) only proposes: an action's `prepare` writes nothing, Staff confirm a card the server draws, and `apply` runs as them through the pages' own functions, with audit rows tagged `"via": "assistant"`. A proposal lists at most 20 changes and expires after 15 minutes.
