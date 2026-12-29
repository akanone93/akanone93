<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0133. A free model is one with open weights, and what the evaluation gate proves

- **Status:** Accepted for the definition (maintainer, 2026-10-29, OQ-1 option A). The model of the gate is accepted (maintainer, 2026-12-24, Q-1); the rule of five nights is proposed (Q-8)
- **Date:** 2026-12-23, revised 2026-12-24
- **Requirements:** `AI-007`, `AI-050`, `AI-051`

## Context and problem

`AI-050` makes the 1.0 release depend on a "supported free provider" reaching 95 % publishable output. No free hosted tier found carries the nightly run of 300 to 500 requests and about 6 million input tokens (measured estimate, 2026-10-29), and free tiers change without notice. What does "free" mean, and what is it that the gate proves?

## Decision drivers

- The claim must stay provable for years, not until a provider changes its price list.
- It must say something about what a customer can run without paying for a licence.
- A failing gate must point at Plux, not at a model that changed overnight.
- The run must be cheap enough to run every night.

## Considered options

1. **Free means open weights that anyone may host without a licence fee; a hosted copy stands in for it in CI.**
2. Free means a hosted tier that costs nothing.
3. Free means a model running on the CI machine itself.

## Decision

Chosen option: **1**.

- A model is **free** when its weights are open and it can be self-hosted at no licence cost. A host may charge for running it. `AI-007` defines the term and `AI-050` uses it (spec 1.38.0).
- **Two tiers.** On every pull request, recorded answers are replayed through the whole pipeline. Every night, `make ai-eval` runs the prompts live. Only the replayed tier can fail a pull request.
- **Publishable** means that the output passes the checks of the publish pipeline, short of signing and storing.

- **The gate's model is a dated open-weight checkpoint,** `DeepSeek-V4-Flash-0731`, at a host that serves it by that name. DeepSeek's own API no longer allows this: the ID `deepseek-v4-flash` is forwarded to a checkpoint that changed three times between September and December 2026.
- **Proposed: 1.0 needs five nights in a row** at 95 % or more, with 110 frozen prompts. A night on which more than 5 % of the calls fail at the provider counts neither way.

## Consequences

- **Positive:** results can be compared over months. If a host disappears, another can serve the same weights. The gate no longer depends on a free tier.
- **Negative:** the project pays for the nightly run, about one dollar or less. A pinned model ages; moving to a newer one is a deliberate change with a run on both.
- **Follow-up:** the first live run records which of the hosts offers JSON mode for the checkpoint (plan, milestone A2). A CI secret and a spending cap are needed.

## Options in detail

### Option 1

True to the reason for the requirement: no customer is tied to a paid provider. It needs a small budget.

### Option 2

Costs nothing, but no tier found is large enough, and the gate would fail when a provider changes its terms.

### Option 3

Fully independent. The free CI machines have no GPU, and a model small enough for them is not the one a customer would choose.
