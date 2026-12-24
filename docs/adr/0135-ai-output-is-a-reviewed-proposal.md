<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0135. AI output is a proposal that a person accepts, change by change

- **Status:** Accepted (maintainer: the stored proposal in October 2026, D-3; the canvas diff, the security rules, the retention and AI under every security profile on 2026-12-24, Q-2 to Q-5)
- **Date:** 2026-12-24
- **Requirements:** `AI-002`, `AI-005`, `AI-006`, `AI-040`, `AI-042`, `AI-043`, `AI-044`, `SRV-040`, `SRV-042`, `STU-069`

## Context and problem

`AI-005` lets AI only propose. A proposal can hold hundreds of changes across several documents, the draft can move on while the model works, and the text the model reads can come from other people: an imported API description, a shared template, a translation. How does a proposal reach the draft without overwriting work, without hiding a dangerous change, and without keeping more data than needed?

## Decision drivers

- A person decides, and sees what they decide on.
- The same locks, validation and undo as any other edit.
- Text in the context may try to steer the model (prompt injection); this must not lead to harm.
- Data kept only as long as it is useful.

## Considered options

1. **A stored proposal, reviewed on the canvas and applied through the ordinary change set; security-relevant changes are treated apart.**
2. Write into the draft at once and let the user undo.
3. A separate branch of the draft for AI output.

## Decision

Chosen option: **1**.

### Life of a proposal

`queued` → `running` → `ready`, `failed` or `cancelled`; then `applied`, `rejected`, `replaced` or `expired`. It records the revision of every document it read. Changes that need each other form a group and are accepted together.

Accepting needs the edit permission and the locks of the drafts it touches. Each change is checked against the current revision; one whose target is gone or whose old value differs is a **conflict** and stays out. What is accepted is validated and written by `ApplyChangeSet` as one undo step. Translations are written under their locale's lock.

The snapshot carries the proposal's ID, and history, comparison and audit show it as AI-generated. Its author is the person who accepted it.

### The visual diff

Plux Canvas draws the page before and after, side by side, with the changed nodes marked. Action graphs are compared as graphs, functions as code. No server render is involved, so [ADR-0113](0113-visual-diff-parked.md) stays as it is. The CLI and MCP show the JSON diff and a link to Studio.

### Security-relevant changes

| Change | Rule |
|---|---|
| Security profile and settings, approved capabilities, environments, telemetry, push, native catalogue | Refused. The model is told so; if it insists, the job fails |
| A plugin capability; a network host the app does not use yet; a function's domain, secret or call to another function; a guard or `requiresAssurance` changed; a `sensitive` mark or a page's protection from screenshots removed | Marked with the reason, left out of "Accept all", accepted one by one |

**Prompt injection.** The model has no tools, no network and no memory between jobs. The worst it can do is propose a bad change. The rules above, the validators and the review are what stands against that; the instructions also mark foreign text as data, but nothing relies on it.

### Data

- Context is built from a list of what **may** leave, not of what may not. `sensitive` fields, secret values and variable values are never on it. Text that looks like a credential, the prompt included, stops the request (`PLX-9008`).
- The prompt and the proposal are kept for `retention.aiProposalDays` (30 days). The conversation with the provider and uploaded images are deleted when the job ends. The audit log keeps metadata only (`AI-040`).
- **AI serves development only** (`AI-044`). A model is called for a person who is authoring, never by the runtime, the gateway, a function, a publish or an approval. An app in production therefore does not depend on AI, and AI works the same under every security profile. What limits it is the organisation's policy: any provider, local ones only, or off.

## Consequences

- **Positive:** AI can never do more than the person using it, and an accepted proposal is an ordinary, undoable edit. A draft edited in the meantime is never overwritten.
- **Negative:** a proposal for a much changed draft can end mostly in conflicts and has to be generated again. With an external provider, the designs of a `maximum` app leave the installation unless the organisation allows local providers only; secrets and `sensitive` fields never do.
- **Follow-up:** a test that only the authoring paths reach the AI packages; the threat model and the privacy documentation get their entries in milestone A12.

## Options in detail

### Option 1

Uses the editing machinery that exists; the new parts are the stored proposal and its review.

### Option 2

The fastest to use. Unreviewed output would be in the draft, and from there one publish away from users; `AI-005` forbids it.

### Option 3

The cleanest isolation, but Plux has one draft per plugin by decision ([ADR-0015](0015-single-draft-with-snapshots-and-locks.md)), and merging branches is a feature of its own.
