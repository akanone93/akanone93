<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# P12 AI Generation — Decisions

> **Status:** Decided, except the rule of five nights in Q-8. D-1 to D-9 and OQ-1 are the
> maintainer's (2026-10-26 to 2026-10-29), as are the answers to Q-1 to Q-10 (2026-12-24, §3).
> D-10 to D-31 were added on 2026-12-23 by the lead and stand unless the maintainer vetoes them.

- **Purpose:** settle the technical questions of P12 up front, so the implementing agent starts
  from decisions instead of reopening them.
- **Scope:** spec §5.1 (P12), §23 (`AI-001` to `AI-060`), `I18N-013`, `SEC-191`.
- **Used by:** the plan [p12.md](p12.md), [ADR-0017](../adr/0017-ai-generation.md) and ADR-0133 to
  ADR-0136.
- **Order of the phases:** P12 is built beside P17 (USSD, in its own session) and before P16. What
  P17 numbers is left free, and only the USSD step waits for it (D-28).
- **Applied:** specification 1.38.0 (the definition of a free model) and 1.39.0 (Q-10).

---

## 1. Decisions of the maintainer

### D-1. Where the AI backend runs

- **Decision:** AI is an **AI component inside `plux-server`**, deployable as its **own role**
  next to `api`, `worker` and `fnrunner` (ADR-0006). Single-node installations run it in the
  same process as the other roles; SaaS installations scale it independently.
- **Reason:**
  - AI requests are I/O-bound. The server spends milliseconds on context assembly (`AI-004`),
    redaction (`AI-040`) and validation (`AI-002`), then waits seconds on the provider.
    Hundreds of requests per second become thousands of mostly idle streams, which the existing
    server handles cheaply. Throughput is bounded by provider capacity, cost and rate limits,
    controlled through quotas and queueing (`AI-041`), not by the server.
  - `AI-002` requires the **same** validators as human edits. Running in-process calls the
    compiler's validators directly on every attempt of the repair loop (`AI-003`), with no
    second copy and no network hop.
  - `SRV-001` and ADR-0006 already define one binary with deployable roles; a separate role
    gives independent scaling and blast radius (a slow provider cannot starve normal API
    traffic) without a second service to build, deploy and observe.
- **Rejected:** a separate AI service outside `plux-server`; it would duplicate or remotely
  call the validators and add a second deployable for no measurable gain.
- **Follow-ups:**
  - `SRV-001` names the roles `api`, `worker` and `fnrunner`; adding the AI role changes its
    wording (spec change, `AGENTS.md` §3) and ADR-0006's role table.
  - What the role holds (database access for context, signing keys: none), how it reaches
    providers, and its name are settled in later decisions of this file.

### D-2. What the AI role holds and how it reaches providers

- **Decision:** the AI role holds **database access** (read context for `AI-004`; write
  proposals, usage and audit records) and **no signing keys**. Provider credentials are stored
  under envelope encryption and unwrapped only at call time (`SEC-106`). Every provider call
  goes through the existing **`egress` role**, which allows only the configured provider hosts.
- **Private addresses:** `egress` refuses private addresses by default. Only providers
  configured by an **installation administrator** may point at private addresses (a local
  Ollama, vLLM or LM Studio). Providers configured by an **organisation** must resolve to
  public addresses. The organisation setting "local providers only" (`AI-040`) is enforced by
  the same rule.
- **Reason:** reuses the isolation the server already has (L-3, L-4, `FN-017`) instead of
  inventing a new one; an organisation cannot turn a provider URL into server-side request
  forgery against the internal network.
- **Rejected:** direct outbound calls from the AI role (no allowlist, SSRF risk); a role with
  no database like `fnrunner` (every context lookup and repair attempt becomes extra round trips
  through `api`).
- **Follow-ups:** a test that asserts the AI role's dependency set (no signer), as ADR-0006 does
  for the other roles; the egress allowlist source for AI providers.

### D-3. How an AI request runs

- **Decision:** **hybrid job model.** `Start` enqueues a job and returns its ID; the AI role
  takes jobs from a database-backed queue with per-organisation and per-user concurrency limits
  (`AI-041`); clients follow progress through a server-streaming `Watch` call that streams
  partial output (`AI-006`). The finished output is stored as a **proposal record** that the
  user accepts or rejects in whole or per change (`AI-005`) and that survives a closed tab or a
  dropped connection. Studio, the CLI (`plux ai`) and the MCP server (`AI-060`) use the same path.
- **Reason:** gives streaming, fairness between tenants and reliability at once; the queue and
  the stored proposal are what quotas, audit and review-before-apply need anyway.
- **Rejected:** one long synchronous streaming call (work lost on disconnect, weak fairness);
  polling-only jobs (no progressive canvas, `AI-006`).

### D-4. What the model writes

- **Decision:** the model returns a list of **edit operations** against node IDs: insert
  subtree, replace node, set property, delete node (exact set fixed in ADR-0017). A new page is
  one "insert root" operation. Subtrees inside an operation are **real document JSON**; there is
  no second authoring format.
- **Reason:** edits touch only the nodes they name (`AI-010` edit selection), each operation is
  one reviewable change (`AI-005` per-change accept or reject), and operations apply as they
  arrive (`AI-006` streaming). Node IDs the model references are validated like everything else.
- **Rejected:** full document JSON for every request (slow and costly on large pages, weak
  models damage untouched parts, per-change review needs a diff after the fact); a compact
  authoring format expanded by the server (a second format to keep in step with the schema;
  revisit only if the evaluation suite shows free models need it).

### D-5. How the model gets the context it needs (progressive disclosure)

- **Decision:** every generation is a short conversation with the model, built up in rounds:
  1. **First request, complete frame.** It carries everything the model needs to do the job
     except the full item details:
     - the **response format**: the reply envelope (`kind`: `need` or `final`), the edit
       operations of D-4, and the **recursive structure** of a node, an action graph and every
       other shape the answer may contain, with the rules for IDs, bindings and references;
     - the **index of everything**: every widget and every action in one line each;
     - the organisation's components, templates, design tokens, data sources, state schemas,
       translation keys and functions (`AI-004`), with secrets and `sensitive` fields removed
       (`AI-040`);
     - the user's prompt and, for an edit, the current selection.
  2. **The model asks.** It replies `need` with the items it wants in full: widgets, actions,
     types, components and so on.
  3. **The server answers** with the full details of exactly those items, including the types
     and enums they reference. The model replies either `need` again or `final` with the edit
     operations carrying the whole result: layout, properties, actions, state and content.
  4. **Validation and repair.** The final answer goes through the full validators; on failure,
     the repair loop (`AI-003`) sends the diagnostics back together with the details of every
     item they mention. A valid answer becomes a proposal (D-3).
- **Rules:**
  - The envelope is plain JSON with a `kind` discriminator, so the same loop works with strict
    structured output and with JSON mode (`AI-002`); it does not depend on native tool calling.
  - Strict output for the `final` reply is checked against a schema the server builds from the
    items the model requested, so properties are checked precisely and the model, not the
    server, chooses the widgets.
  - The number of `need` rounds is capped by a registry limit (`LIM-001`).
  - The conversation only grows by appending; the first request is identical for the same
    runtime version and organisation context, so provider prompt caching makes later rounds and
    later jobs cheap.
- **Measured (2026-10-28):** index of all 207 widgets ~4.7k tokens; full details of all
  widgets ~58k, types and enums ~12k, all 58 actions ~6k. Sending everything in full is about
  76k tokens plus organisation context, which excludes 32k-context local models.
- **Rejected:** everything in full in every request (size and cost); the server picking
  widgets by relevance or similarity search (the server guesses for the model and narrows the
  design); fine-tuning a model on the schema (cost, and ties Plux to one model, against
  `AI-001`).

### D-6. What each configured model can do (capability profile)

- **Decision:** when an administrator submits a model (base URL, model ID, credential), Studio
  shows a loading state with a message while the server sends a few small **test calls** to it:
  strict JSON Schema output, a recursive schema, JSON mode, one image input, prompt-cache
  reporting. The administrator then moves to the next settings screen with every **detected**
  capability filled in and every **undetected** setting (for example the context window)
  **left empty** until the administrator fills it. Plux keeps no built-in table of known models
  and never pre-fills a guess. The result is the model's **capability profile**; the test can be
  re-run from Admin at any time.
- **Use of the profile:** strict or JSON mode for D-5; whether the first request fits the
  context window; Studio hides features the model cannot do (no screenshot input without
  image support, `AI-011`).
- **Also decided:**
  - **Task routing:** an organisation may assign a different configured model per task, for
    example generation on one model and translations and mock data on a cheaper one.
  - **Fallback:** a second configured provider may take over when the first is down or rate
    limited; the switch is recorded in the audit record of the request (`AI-040`).
- **Rejected:** a capability form filled in by hand (often wrong); a built-in table of common
  models (goes stale, and a guess is never shown as a fact).

### D-7. Evaluation suite and the 1.0 gate

- **Decision:** two tiers.
  1. **Every pull request: replayed model answers.** Real responses are recorded once and
     replayed, so the whole pipeline (protocol, `need` rounds, validation, repair, proposals) is
     tested hermetically and deterministically. Requirement IDs get their tests here
     (`QA-070`).
  2. **Nightly, live:** `make ai-eval` runs the 100+ prompts (`AI-050`) against **DeepSeek V4
     Flash**, the only model run in CI, through its OpenAI-compatible API. The API key is a CI
     secret; the exact model ID is pinned. "Publishable" means the output passes the publish
     pipeline checks short of signing and storing. Results per prompt (pass, repair attempts,
     tokens, time, prompt template version, `AI-051`) are kept as a workflow artifact and
     appended to a history file on a dedicated `ai-eval-history` branch, not on `main`.
- **Both output modes are first-class.** The pipeline MUST work with models that enforce the
  schema strictly **and** with models that only return valid JSON (JSON mode, `AI-002`); the
  capability profile (D-6) selects the mode. Neither path is a degraded fallback: both are
  covered by the replayed tests of tier 1.
- **Order of work (live runs):**
  1. **Strict stage, development runs:** Google Gemini Flash on its free tier through the
     OpenAI-compatible endpoint, with strict JSON Schema output. Small runs (10 to 20 prompts)
     while the protocol, prompts and validators are built; its daily cap is too low for the full
     suite. Known limitation to test early: union types (`anyOf`) are reported to fail there.
  2. **JSON-mode stage and the gate:** DeepSeek V4 Flash in JSON mode runs the full nightly
     suite and is the 1.0 exit gate. Whether it also enforces strict schemas is checked by the
     capability test (D-6) and does not change the gate.
- **Manual tests, documented with the other manual tests:** a local deployment (Ollama or a
  self-hosted open-weight model) and Claude. Neither is a CI gate; local is lowest priority.
- **"Free provider":** decided as OQ-1 option A below.
- **Measured need of one nightly run (estimate, 2026-10-29):** 100 prompts, about 3 rounds each,
  10k to 30k tokens per call: 300 to 500 requests and about 6M input tokens. No free hosted tier
  found covers that (Groq free ~200k tokens a day; Gemini free tens to hundreds of requests a
  day; OpenRouter free 1,000 requests a day after a one-time credit, with throttled, often
  retired models). DeepSeek V4 Flash costs about one dollar or less per run at published rates.

### D-8. Prompt text and the first-request frame (`AI-051`)

- **Decision:**
  - **The frame is generated, never hand-written.** `make gen` produces the response format,
    the recursive structures, the index of everything and the detail block of every widget,
    action and type from `schema/` and the descriptors. The output is committed like all
    generated code (`CI-003`), so every schema change shows up in the prompt diff.
    *Changed while building A1 (2026-12-24):* the server renders the same text at start from
    the embedded schemas and the generated registry, and golden files are what is committed.
    The purpose is kept (generated, every change visible in review); no second generator and
    no way for the text to be older than the compiler.
  - **The instructions are hand-written, versioned files**, one per task (page, plugin, edit,
    action graph, translation, mock data, function), as standard-library Go templates under
    `backend/internal/ai/prompts/`, each with a version number. Every evaluation result and
    every audit record stores the version used.
  - **Golden tests** render each prompt for fixed inputs and compare it with a stored copy, so
    prompts are deterministic and every change is visible in review.
- **Rejected:** prompts stored in the database and editable by administrators (they would
  leave the evaluated, versioned path `AI-051` requires).

### D-9. Function scaffolding (`AI-020`)

- **Decision:**
  1. **Same loop as D-5.** The first-request frame carries the `plux-fn` SDK interface and the
     approved crate list; the `final` answer is the Rust source, its unit tests and the
     function's input and output types.
  2. **Checks before compiling:** approved crates only, no build scripts or procedural macros
     outside the allowlist (`FN-016`), size limits from the registry.
  3. **Build and test in the `builder` role.** Compiler errors and failing tests are the
     diagnostics of the repair loop (`AI-003`, up to 3 attempts).
  4. **The result is a proposal** (D-3) with the code, the tests and their results. Nothing is
     deployed until the user accepts it **and** runs the normal function deploy flow.
- **To measure early in P12:** the time of one build and test cycle on the P7 `builder` image;
  if repairs make it too slow, add a warm build cache in `builder`, never skip the check.

### OQ-1. What "free provider" means (resolved)

- **Question:** does DeepSeek V4 Flash count as a "free provider" (`AI-050`, `AI-007`)? Decided
  2026-10-29: **option A.** "Free" means **open-weight and self-hostable at no licence cost**;
  the hosted API of such a model stands in for a self-hosted copy in CI. Follow-up: reword
  `AI-050` and `AI-007` accordingly in the P12 pull request (spec change, `AGENTS.md` §3; ADR
  because `AI-050` is a `MUST`), then `make spec-lint`.
- **Done:** spec 1.38.0 and [ADR-0133](../adr/0133-free-models-and-the-evaluation-gate.md)
  (2026-12-23).

### What changed since these decisions were taken

Checked on 2026-12-23. Each point is taken up where the last column says.

| Decision | What is different | Taken up in |
|---|---|---|
| D-7 pins the model ID `deepseek-v4-flash` | DeepSeek retired that model. The name is still accepted, but its requests go to the current Flash checkpoint, `DeepSeek-V4.1-Flash-1214` since 2026-12-14, the third change since September. A model can no longer be pinned at DeepSeek's own API | Q-1 |
| D-5 rejects "the server picking widgets by relevance" | `AI-004` still says that the context is "selected by relevance". D-5 is newer and is the maintainer's; the requirement was never reworded | Q-10 |
| D-2 lets only installation providers reach private addresses, through `egress` | `egress` checks that a caller has a certificate of the internal CA, not which role it is. Without a new rule, an exemption for a local model would open the same address to every function | Q-7 |
| D-1 names the single-node roles | The roles `gateway`, `egress` and `builder` exist as well, and P17 adds `ussd` | D-10, Q-10 |
| `AI-005` asks for a visual diff | The publish flow's server-rendered visual diff is parked ([ADR-0113](../adr/0113-visual-diff-parked.md)) | Q-2 |
| P10 and P11 hand P12 "the trace file as input for AI debugging help" | No requirement asks for it | Q-9 |

---

## 2. Decisions of the lead

The maintainer may veto any of these. Each closes a gap that D-1 to D-9 leave, or follows from how
the code works today.

### Server

- **D-10. The role is named `ai`.** It takes jobs from a queue of its own (`ai`) in the existing
  job system, so a slow provider never holds up a publish. It has **no listener**: work arrives
  through the database, progress leaves through the shared event log (`cache.Logs`, as Studio's
  event stream does), and calls to providers leave through `egress`. It receives the
  envelope-encryption half of the signing abstraction, never a signer. A single-node installation
  adds `ai` to its roles and runs `egress` beside it, through a Compose profile `ai`.
- **D-11. Providers live in the database, not in the configuration file.** The file keeps only what
  an operator must hold: whether the installation permits AI at all, and which private hosts a
  local model may use (Q-7). Providers, models, capability profiles and the model of each task are
  managed through the API, by Studio and `plux ai`. An installation administrator adds
  **installation providers** and says which organisations may use them; an organisation adds its
  own. For each task, the organisation's choice wins over the installation's default. Appendix H's
  `ai.provider`, `ai.endpoint` and `ai.model` are dropped: they fit one provider and one model.
- **D-12. A job can resume.** The `ai` role stores each completed round. When a process dies, the
  next one continues from the last stored round, so a restart costs at most one call. A provider
  error is retried inside the job with backoff, then handed to the fallback provider (D-6); the
  queue itself never repeats a finished round.
- **D-13. Error codes** take `PLX-9000`–`9099`; the list is in plan §5.7. A provider's own error
  text is never shown to other users or logged, because it can repeat parts of the prompt.

### What the model writes

- **D-14. The operations.** D-4 left the exact set open. It is: `createDocument`, `insertNode`,
  `replaceNode`, `moveNode`, `setValue`, `unsetValue`, `deleteNode`, `upsertEntry` and
  `removeEntry`. The last two serve the named lists of a document: state entries, parameters, data
  sources, forms, animations. `moveNode` is new against D-4: without it, a move is a delete and an
  insert, and the node loses its identity and every reference to it. There is **no operation that
  deletes a page, a plugin or a function**; that stays with a person (`STU-070`).
- **D-15. The model never sees or writes a UUID.** The server gives existing entities short aliases
  (`n12`), and the model names new ones itself (`@header`). The server translates both ways and
  mints the UUIDv7. A UUID costs many tokens, and one wrong character breaks a reference.
- **D-16. The server turns operations into a change set** with `test` operations on what they
  replace, applied by the existing `ApplyChangeSet`: one transaction, one undo step, the same
  validation and locks as a person's edit (`AI-002`, `STU-069`).
- **D-17. Text.** The model writes text in the app's default locale, or uses an existing
  translation key where one fits. It does not create keys: moving a text to a key stays the action
  it is today (`I18N-007`), and translation messages have a lock of their own.

### Review

- **D-18. Life of a proposal.** `queued` → `running` → `ready`, `failed` or `cancelled`; a ready
  proposal becomes `applied` (whole or in part), `rejected`, `replaced` or `expired`. Changes that
  depend on each other, such as a new page and the button that opens it, form one group and are
  accepted together.
- **D-19. A draft that moved on.** Generating needs no lock. Accepting needs the locks of the
  drafts it touches, as any edit does. If a document changed meanwhile, each change is checked
  against the current revision: one whose target is gone, or whose old value differs, is shown as a
  **conflict** and cannot be accepted; the rest can.
- **D-20. Follow-ups.** On a ready proposal the user can write a further instruction ("make the
  header smaller"). It starts a new job that knows the first proposal and replaces it. There is no
  general chat: the assistant changes documents and answers no questions.
- **D-21. Streaming** (`AI-006`). The server checks each finished operation and sends it on. Studio
  draws it on a proposal layer above the canvas, visibly provisional, and never writes it to the
  draft. Half an operation is never drawn.
- **D-22. Marking.** The author of an accepted change is the person who accepted it. Its snapshot
  carries the proposal's ID, so history, comparison and audit show "AI" with the prompt version,
  provider and model. The audit log records each request, acceptance, rejection and provider change.

### Tasks

- **D-23. Translations** (`AI-030`, `I18N-013`). The glossary belongs to the organisation: a term,
  its translation per locale and a "do not translate" mark, edited with `translations.approve`. It
  is database content and no part of the document schema. The server checks each suggestion without
  the model: valid MessageFormat, the same placeholders, the key's length limit, the glossary, the
  do-not-translate terms. An accepted suggestion gets the state `translated`, never `reviewed` or
  `approved`, and is written under the locale's own lock.
- **D-24. Accessibility fixes** start from a finding in Problems. A fix is offered only when that
  finding is gone and no new one appears.
- **D-25. Mock data** fills the `mock` of data sources and parameters from their declared types.
  It is invented, never copied from the app's real data.
- **D-26. App from a prompt.** The wizard creates a blank app, then the job runs on its draft and
  shows a proposal on the app canvas. Cancelling leaves the blank app.
- **D-27. Screenshots and sketches** (`AI-011`). PNG, JPEG and WebP, decoded and encoded again on
  the server, which drops their metadata. An image is deleted when its job ends and never becomes
  an asset.
- **D-28. USSD.** When a plugin is enabled on the USSD channel, the index shows each element's class
  and the repair loop receives the channel's findings, so the model avoids blocked elements or
  offers an alternative. The step starts when P17 is finished (maintainer, 2026-12-24);
  the rest does not wait.
- **D-29. Function scaffolds** (`AI-020`, D-9). The build runs as an ordinary function job of the
  `worker` with the purpose **check**: compiled and tested in `builder`, never signed, so that it
  cannot be deployed. A scaffold uses the `plux-fn` SDK and crates the organisation has already
  uploaded, because the builder has no network.

### Rest

- **D-30. Which model to recommend** (`AI-007`). The guide lists the models the evaluation suite
  ran, with result and date. The product has no built-in list (D-6).
- **D-31. Licence and edition.** Everything is in the open-source edition. The server part
  (`backend/internal/ai/`) is AGPL-3.0-only by file header; the operation schema (`schema/ai/`),
  which the CLI shares, is Apache-2.0. No dependency is added, unless Q-6 decides otherwise.

---

## 3. Questions to the maintainer, answered 2026-12-24

| Question | Answer |
|---|---|
| Q-1, Q-2, Q-3, Q-5, Q-7, Q-9, Q-10 | **As recommended** |
| Q-4 AI under `maximum` | **No restriction.** "The AI is used for development. Nothing other than developing a plugin should use AI, so production is safe; we allow AI's full feature on all security levels." This is neither A nor B: no rule per profile and no switch per app. The reason became a requirement of its own, `AI-044`: only authoring may call a model |
| Q-6 MCP | **Parked.** `AI-060` and ADR-0136 stay as they are; milestone A10 is dropped |
| Q-8 Numbers and permissions | Permissions and limits as listed. **The rule of five nights is open:** the maintainer asked what it means |

The questions are kept below as they were asked.

These are the maintainer's by `AGENTS.md` §7 (a security default, a limit, a gate, a dependency,
the reading of a requirement) or because they set the scope of 1.0. The plan follows the recommendations; a different choice changes only
the parts named.

### Q-1. Which model is the 1.0 gate, now that DeepSeek V4 Flash cannot be pinned?

- **A (recommended). Pin the open weights, not DeepSeek's API.** `DeepSeek-V4-Flash-0731` is
  published under MIT, and several OpenAI-compatible hosts list it under that name. The same weights
  stay available from another host, so a result can be compared over months. This also fits OQ-1:
  the gate runs what a customer could run. To check first (milestone A2): which of the hosts offers
  JSON mode for it; the search did not confirm this for any host.
- **B. Follow DeepSeek's current model** (`deepseek-flash`) and record which checkpoint answered.
  Always the newest model, but a drop in the pass rate can come from Plux or from DeepSeek.
- **Cost:** about one dollar or less per night in both cases, at the prices listed in §4.

### Q-2. May the canvas draw the visual diff of a proposal (`AI-005`)?

- **A (recommended). Yes.** Studio draws before and after side by side with Plux Canvas and marks
  the changed nodes. It is immediate, needs no server render, and does not wait for ADR-0113.
  Action graphs are shown as graphs and functions as a code diff. The CLI shows the JSON diff and a
  link to Studio.
- **B. Real device renders.** The most faithful, but it brings back what ADR-0113 parked: minutes of
  waiting, and three runtime defects to fix first.

### Q-3. What may a proposal do to security settings?

- **A (recommended). Two rules.** (1) It can never change the app's security profile and settings,
  approved capabilities, environments, telemetry, push or native catalogue: such an operation is
  refused. (2) It may add a plugin capability, a network host, a function's domain, secret or call
  to another function, change a guard or `requiresAssurance`, or remove a `sensitive` mark, but
  such a change is marked, left out of "Accept all", and accepted one by one.
- **B. Refuse all of them.** Simpler, but "a page that loads our rates" could then never add its own
  data source.
- **C. Only show them in the diff.** Easy to overlook in a proposal of 200 changes.

### Q-4. AI under the security profile `maximum`

- **A (recommended). Local providers only.** For apps with the profile `maximum`, context never
  leaves the installation. An operator can tighten a profile but not loosen it (`SEC-182`), and
  this follows the same rule. `standard` and `strict` leave the choice to the organisation.
- **B. Also allow external providers,** after an owner enables it for the app with a reason and a
  step-up. More useful for a bank that has a contract with a provider.

### Q-5. How long are prompts kept?

`AI-040` keeps only the metadata of a request in the audit log.

- **A (recommended). 30 days, configurable** (`retention.aiProposalDays`, at least 1). The prompt
  and the proposal are kept for that time, so a person can return to them; the conversation with
  the provider is deleted when the job ends. None of it is ever logged.
- **B. Nothing after acceptance or rejection.** The least data, but "why did the AI do this?" can
  no longer be answered the next day.

### Q-6. The MCP server (`AI-060`, a SHOULD)

- **A (recommended). A local command, `plux mcp`,** written on the standard library. An external
  agent on a developer's machine reads apps and proposes changes with that person's own
  permissions. It has no tool that accepts, publishes or approves. There is no new network endpoint
  and no dependency.
- **B. The same command on the official Go SDK** (v1.9.1, Apache-2.0 and MIT). It follows the
  protocol's revisions by itself, but its `go.mod` names eight direct modules, each of which needs
  an entry in the allowlist.
- **C. Also a remote endpoint on the server.** It needs OAuth authorisation for third-party agents
  and is a new public attack surface; better after 1.0.
- **D. Leave MCP out of 1.0.**

### Q-7. How `egress` lets a local model through (carries out D-2)

- **Recommended:** the `egress` configuration gets `ai.privateHosts`, a list of host and port pairs
  that is empty by default. It applies **only** to a caller whose client certificate names the `ai`
  role, so functions still cannot reach those addresses. The addresses a host resolves to are still
  checked against the metadata ranges, which are never allowed. Setting the list prints a distinct
  warning at start.

### Q-8. Numbers and permissions to approve

- **Permissions.** `ai.use` (per app; owner, admin, developer, designer, translator) and `ai.manage`
  (organisation, high risk, step-up; owner, admin). Each task also needs the permission of the edit
  itself, so AI never widens anyone's rights. The planned name `studio.ai.use` follows the
  catalogue's form (P11 plan, O-19). Switching AI off for the organisation, a team or a person is a
  restriction on `ai.*`, which exists already (`GOV-006`).
- **Limits** (new registry keys; the enforcing component is the server):

  | Key | Default | Maximum | Bounds |
  |---|---|---|---|
  | `ai.requestsPerHourPerUser` | 60 | 10,000 | Jobs one person starts |
  | `ai.concurrentPerUser` | 2 | 20 | Jobs of one person at a time |
  | `ai.concurrentPerOrganization` | 10 | 1,000 | Jobs of one organisation at a time |
  | `ai.queuedPerOrganization` | 100 | 10,000 | Jobs waiting |
  | `ai.tokensPerDayPerUser` | 2,000,000 | 1,000,000,000 | Input and output together; about 30 pages |
  | `ai.tokensPerMonthPerOrganization` | 100,000,000 | 1,000,000,000,000 | About 1,600 pages |
  | `ai.needRounds` | 4 | 10 | Times the model may ask for details (D-5) |
  | `ai.repairAttempts` | 3 | 3 | `AI-003` |
  | `ai.promptBytes` | 16,384 | 262,144 | The user's text |
  | `ai.imageBytes` | 5,242,880 | 20,971,520 | One image |
  | `ai.imagesPerRequest` | 4 | 10 | Images |
  | `ai.outputTokens` | 32,000 | 200,000 | One answer |
  | `ai.conversationBytes` | 1,048,576 | 8,388,608 | The whole conversation |
  | `ai.operationsPerProposal` | 2,000 | 20,000 | Operations |
  | `ai.jobDuration` | 600,000 ms | 1,500,000 ms | One job, below the queue's 30 minutes (planned as `ai.jobSeconds`; the registry counts time in milliseconds) |
  | `ai.providersPerOrganization` | 10 | 100 | Providers |
  | `ai.glossaryTerms` | 2,000 | 50,000 | Terms per organisation |

- **The gate for 1.0.** The nightly suite has 110 frozen prompts (plan §8.2). Plux 1.0 needs at
  least 95 % on **five nights in a row**. One good night is not proof, because answers vary. A night
  on which the provider fails for more than 5 % of the calls counts neither for nor against.

### Q-9. AI help from a debugging trace

- **A (recommended). Not in 1.0.** Two plans mention it, no requirement asks for it, and a trace
  holds run-time values that would need their own redaction.
- **B. Add it as a SHOULD requirement.**

### Q-10. Wording of the specification

Applied together with the answers above, as spec 1.39.0. The exact text is in plan §4.1.

| ID | New wording, in short | Why |
|---|---|---|
| `AI-004` | "… selected by relevance to fit the model's context window …" becomes "… The first request **MUST** carry an index of every widget, action and organisation item and the structure rules of the answer; the server **MUST** then add the full details of exactly the items the model asks for …" | D-5 |
| `AI-005` | Adds how the visual diff is drawn (Q-2) and that `ai.use` never replaces the permission of the edit | Q-2, Q-8 |
| `AI-042` (new, MUST) | The two rules for security-relevant changes | Q-3 |
| `AI-043` (new, MUST) | What is stored, for how long, and that provider conversations and images are deleted when the job ends | Q-5 |
| `AI-040` | Adds that apps under `maximum` use local providers only | Q-4 |
| `AI-060` | Names `plux mcp`: reads and proposes, never accepts | Q-6 |
| `SRV-001`, §6.3, §6.7 (L-3), Appendices F and H | The role `ai`, and that it never holds a signer | D-1, D-10, D-11 |

### Actions only the maintainer can take

- **The penetration test** (`SEC-191`). It must be independent, so a firm has to be engaged. Book it
  when P12 starts; it runs after the feature freeze (milestone A12) and gates the 1.0 tag. The AI
  milestones do not wait for it.
- **The evaluation account.** An API key for the host chosen in Q-1, stored as the CI secret
  `PLUX_AI_EVAL_KEY`, with a spending cap at the provider.

---

## 4. Sources

Read on 2026-12-23. DeepSeek's site is not reachable from the working environment; its statements
were read as search excerpts of the official pages and should be confirmed when the account is set up.

- DeepSeek, [Models & Pricing](https://api-docs.deepseek.com/quick_start/pricing) and
  [Change Log](https://api-docs.deepseek.com/updates): `deepseek-flash` is served by
  `DeepSeek-V4.1-Flash-1214`; `deepseek-v4-flash` is retired and forwarded; per million tokens
  $0.15 to $0.30 input and $0.60 to $1.20 output, off-peak and peak.
- DeepSeek, [JSON Output](https://api-docs.deepseek.com/guides/json_mode) and
  [Tool Calls](https://api-docs.deepseek.com/guides/tool_calls): JSON mode on chat completions;
  strict schemas only through tool calls there, marked beta.
- Hugging Face, [DeepSeek-V4-Flash-0731](https://huggingface.co/deepseek-ai/DeepSeek-V4-Flash-0731):
  the weights and the MIT licence.
- Host lists for the 0731 checkpoint:
  [Artificial Analysis](https://artificialanalysis.ai/models/deepseek-v4-flash/providers),
  [Requesty](https://www.requesty.ai/model/deepseek/deepseek-v4-flash-0731). Their prices disagree;
  DeepInfra is listed between $0.05 and $0.08 input and $0.14 and $0.18 output per million tokens.
- Ollama, [Structured outputs](https://docs.ollama.com/capabilities/structured-outputs): JSON Schema
  output through the OpenAI-compatible API.
- [modelcontextprotocol/go-sdk](https://github.com/modelcontextprotocol/go-sdk) v1.9.1 of
  2026-12-07: version, licence and `go.mod` read from `proxy.golang.org`.
