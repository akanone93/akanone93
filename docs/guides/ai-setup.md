<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# AI Setup Guide

How an operator switches AI generation on, how an administrator connects a model, and what
leaves the installation. AI serves people who are developing an app. No device, publish,
approval or release ever asks a model (`AI-044`), so an outage of a model never touches
production.

The decisions are in [ADR-0017](../adr/0017-ai-generation.md),
[ADR-0133](../adr/0133-free-models-and-the-evaluation-gate.md) and
[ADR-0134](../adr/0134-the-ai-role-and-the-way-to-providers.md).

## 1. Four switches, all off

Nothing is sent anywhere until all four are on:

| Switch | Who | Where |
|---|---|---|
| The installation permits AI | operator | `ai.enabled` |
| A provider with a model that passed its test | installation or organisation administrator | `AiProviderService` |
| The organisation's policy: `off`, `local` or `any` | organisation administrator | `SetAiPolicy`; `off` until somebody chooses |
| The person may use AI | whoever grants roles | permission `ai.use`, and the permission of the edit itself |

## 2. Run the role

The `ai` role takes requests from the database and asks the model. It opens no listener and
signs nothing. Its only way out is the `egress` role, over mutual TLS.

**Compose.** The `ai` profile starts it. Add `ollama` for a model on the same machine:

```bash
COMPOSE_PROFILES=ai,ollama make compose-up
```

A stack made before the profile existed gets a new internal CA from this command. Restart its
other services once, so that they load their new certificates.

**Kubernetes.** The chart starts the role, and `egress` with it:

```bash
helm upgrade plux deploy/helm/plux --namespace plux --reset-then-reuse-values --set ai.enabled=true
```

**One process.** A small installation can run every role in one process. The `ai` role still
calls `egress` over mutual TLS, so the host in `egressAddr` must be a name in the certificate:

```yaml
server:
  roles: [api, worker, egress, ai]
ai:
  enabled: true
  egressAddr: "plux.internal:8444"
  internalTLS: { caFile: "/etc/plux/internal/ca.crt", certFile: "/etc/plux/internal/tls.crt", keyFile: "/etc/plux/internal/tls.key" }
egress:
  listen: ":8444"
  internalTLS: { caFile: "/etc/plux/internal/ca.crt", certFile: "/etc/plux/internal/tls.crt", keyFile: "/etc/plux/internal/tls.key" }
```

Without a process that has the role, requests are accepted and wait.

## 3. Allow a model of your own

`egress` refuses private addresses, and a model on your own machine usually has one. Name its
host and port in `egress.ai.privateHosts`, for **three** roles: `egress` lets the `ai` role
through, and `api` and `ai` tell by the list that the provider is local.

```yaml
egress:
  ai:
    clientName: "plux-ai"             # the DNS name in the ai role's certificate
    privateHosts: ["ollama:11434"]
```

- Only the `ai` role gets through, known by its certificate. A function that names the same
  host is refused.
- Loopback, link-local and cloud metadata addresses stay refused, also for a listed host.
  `localhost` therefore never works: give the model server a name on the internal network.
- `egress` prints a warning at start while the list is not empty.
- In Compose, `ollama:11434` is listed already. In the chart, set `ai.privateHosts`, and allow
  the address in `networkPolicy.extraEgress.egress`, because a NetworkPolicy cannot name a host.

A provider counts as **local** when an installation administrator added it and its host is on
this list. The policy `local` means exactly these.

## 4. Connect a provider and a model

Any server that speaks the OpenAI-compatible chat completions API works (`AI-001`). Studio has
no page for this yet; until it does, the calls of `AiProviderService`
([API](../reference/api.md)) do it. They need `ai.manage`, or an installation administrator
when they set `installation_wide`, and always a fresh confirmation with the second factor.

1. **`CreateAiProvider`** with a key, a name, the base URL (`http://ollama:11434/v1`,
   `https://api.example.com/v1`) and, where the provider wants one, a credential. The
   credential is stored encrypted and never returned; you only see its last characters. An
   installation provider also says which organisations it is offered to.
2. **`CreateAiModel`** with the name the provider uses, and the size of the context window if
   you know it. Leave it empty rather than guess.
3. **Wait for the test.** The role asks the model a few small questions and stores what it can
   do: how firmly it keeps to a JSON form, whether it reads images, whether it reports tokens.
   `ListAiProviders` shows the result, and a failed test says why. Only a tested model is used.
4. **`SetAiTaskModel`**, if you want to: another model per task, and a second one that takes
   over while the first cannot be reached. Without a choice, the first model does everything.
5. **`SetAiPolicy`** to `local` or `any`.

A provider that is moved to another host needs its credential again, so that the old one is not
sent to a stranger. Its models are tested anew.

**Which model?** Two kinds cost no licence (`AI-007`): an open-weight model on your own machine,
where no text leaves the installation, and an open-weight model at a hosted provider. This guide
will name models once the evaluation suite has measured them (`AI-050`); none has been measured
yet. Until then: a model has to follow a JSON Schema or at least answer in JSON, and a context
window of 32,000 tokens is the least that is useful.

## 5. What is sent, and what is kept

- **Sent to the provider:** the person's prompt, and from the app it is about the screens,
  components, names, design tokens and texts that the task needs.
- **Never sent:** secrets, values of environments, security settings, and anything marked
  `sensitive` (`AI-040`). A prompt that looks as if it held a credential is refused before
  anything is sent (`PLX-9008`).
- **Kept:** the prompt and the proposal for `retention.aiProposalDays` (30). The conversation
  with the model is deleted as soon as the request ends (`AI-043`). Prompts and answers are
  never logged.
- **Audited:** who asked, which provider and model answered, the purpose and the tokens; not the
  text.

## 6. Limits

These hold for everybody. An operator can lower them for the installation, and an administrator
for an organisation; a limit cannot be raised above its default ([registry](../reference/limits.md),
`LIM-002`):

| Limit | Default |
|---|---|
| `ai.requestsPerHourPerUser` | 60 |
| `ai.tokensPerDayPerUser` | 2,000,000 |
| `ai.tokensPerMonthPerOrganization` | 100,000,000 |
| `ai.concurrentPerUser`, `ai.concurrentPerOrganization` | 2, 10 |

`GetAiUsage` reports what was used, by person, task and model. A hosted provider bills by its own
count, so set a spending limit there too.

## 7. When it does not work

| What you see | Look at |
|---|---|
| Requests stay "queued" | Does a process with the `ai` role run? Its log says `component started` for `ai`. |
| `PLX-9002`, not reachable | A name `egress` cannot resolve, `localhost`, a private address that is not in `privateHosts`, a port other than 443 and 80 on a public host, or a NetworkPolicy. The log of `egress` names the reason. |
| `PLX-9003`, credential refused | The credential, and whether the provider expects one at all. |
| `PLX-9005`, no model | The test of the model: only one that passed is used. |
| `PLX-9006`, not allowed | `ai.enabled`, the policy, and whether the policy is `local` while the provider is not. |
| `PLX-9014`, unexpected answer | The base URL: most servers want the `/v1` at its end. |

All codes: [errors.md](../reference/errors.md). Metrics: `plux_ai_requests_total`,
`plux_ai_request_seconds`, `plux_ai_call_seconds`, `plux_ai_tokens_total` and
`plux_ai_repairs_total`. They are counted in the process that has the role and served on the
`/metrics` of the `api` role, so they show only where both roles share a process; a process
without the `api` role serves no metrics yet.
