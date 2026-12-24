<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0017. AI generation: any OpenAI-compatible model, edit operations and validation-driven repair

- **Status:** Accepted (maintainer decisions D-1 to D-9, 2026-10-26 to 2026-10-29; the operation set completed by the lead, 2026-12-23)
- **Date:** 2026-12-23
- **Requirements:** `AI-001` to `AI-004`, `AI-006`, `AI-010`, `AI-011`, `AI-020`, `AI-051`

## Context and problem

AI is a first-class way to author in Plux 1.0. It must work with models an operator chooses, including free and local ones, and must produce only documents that pass the same validators as a person's edit (`AI-002`). Weak models, small context windows and different output modes are the normal case, not the exception.

How does Plux talk to a model, what does the model return, and how does a wrong answer become a right one?

The full reasoning is in the [decision record](../plans/p12-decisions.md); this ADR states the design.

## Decision drivers

- No dependence on one provider or one model (`AI-001`).
- The compiler's validators decide what is valid, never the model.
- It must work on a model with a 32k context window and only JSON mode.
- Every change must be reviewable on its own (`AI-005`) and applicable while the answer streams (`AI-006`).
- What the model is told must be versioned, tested and never drift from the schema (`AI-051`, `CI-003`).

## Considered options

1. **A short conversation: a full index first, details on request, edit operations back, repaired by the compiler's diagnostics.**
2. One request with the complete schema and catalogue; the model returns whole documents.
3. The server picks relevant widgets by similarity search and sends only those.
4. Native tool calling: the model edits the document through tools.

## Decision

Chosen option: **1**.

### The conversation

1. The first request carries the response format, the structure rules, one line for every widget and action, the organisation's own items, the prompt and the current selection.
2. The model answers `{"kind": "need", …}` with the items it wants in full, or `{"kind": "final", …}`.
3. The server adds the full details of exactly those items. The number of rounds is the limit `ai.needRounds`.
4. The final answer passes the structural schema and the compiler. Diagnostics go back to the model with the details of the items they name, at most three times (`AI-003`).

The envelope is plain JSON with a `kind`. It works with strict JSON Schema output and with JSON mode, and both are tested as equals. Which one is used comes from the model's **capability profile**, measured by test calls when the model is added. A capability that was not detected stays empty; Plux never guesses.

The conversation only grows by appending, so provider prompt caching works.

### The operations

The model returns operations on entities, not documents.

| Operation | Effect |
|---|---|
| `createDocument` | A new page, component or action graph with its content |
| `insertNode` | A subtree under a parent, in `children` or a slot, at an index |
| `replaceNode` | A subtree in place of a node |
| `moveNode` | A node with its subtree to another parent or index; it keeps its identity |
| `setValue`, `unsetValue` | One value of an entity, such as a property, an event or a style |
| `deleteNode` | A node with its subtree |
| `upsertEntry`, `removeEntry` | One entry of a named list: state, parameters, data sources, forms, animations |

A subtree is ordinary document JSON; there is no second authoring format. No operation deletes a page, a plugin or a function. The JSON Schema of the operations is `schema/ai/operations.schema.json`.

**Identifiers.** Existing entities get short aliases (`n12`), new ones are named by the model (`@header`). The server translates and mints the UUIDv7 (`SCH-002`). An alias it does not know is a diagnostic.

**Application.** The server applies the operations to a copy of the project and compares it with the original. The differences are the changes a person reviews ([ADR-0135](0135-ai-output-is-a-reviewed-proposal.md)), so a repair leaves no trace in them, and no operation can hide a security-relevant change. Accepted changes are checked against the current draft and written with `ApplyChangeSet`, in one transaction and one undo step.

### What the model is told

The server renders the structure rules, the index and the detail blocks at start, from the JSON Schemas and the generated widget and action registry it is built with; golden files show every change of the text in review. Nothing is generated in between, so the model can never be told something the compiler does not know. The instructions are hand-written Go templates per task under `backend/internal/ai/prompts/`, each with a version that every result and audit record stores. Administrators cannot edit them.

### Tasks

Page, plugin, app skeleton, edit of a selection, action graph, mock data, translation, accessibility fix and function scaffold all run this loop. They differ in the instruction, the context and the check at the end. For a function, the check is a build and its tests in the `builder` role.

## Consequences

- **Positive:** a 32k model can use the whole catalogue: the index of 207 widgets is about 4.7k tokens, against about 76k for everything in full (measured 2026-10-28). An answer touches only what it names. A new widget is known to the AI as soon as the server is built with it.
- **Negative:** two to three calls per answer instead of one, so the first result comes later. The operation set is one more contract to keep in step with the document schema; a test generates every operation for every document kind.
- **Follow-up:** `AI-004` describes this conversation since specification 1.39.0.

## Options in detail

### Option 1

Meets every driver. Its cost is latency, which streaming and prompt caching soften.

### Option 2

One call, and simple. It excludes 32k models, costs the most tokens, and a weak model damages the parts of a page it should have left alone. Reviewing single changes needs a diff made afterwards.

### Option 3

The smallest request. But the server then guesses what the design needs, and a widget it did not pick does not exist for the model.

### Option 4

A natural fit for strong models. Free and local models support tools unevenly, and `AI-001` makes them the default. The operations can be offered as tools later without changing the rest.
