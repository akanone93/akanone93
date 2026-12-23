<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0134. The `ai` role: no listener, no signer, and providers reached only through `egress`

- **Status:** Proposed. The role, its rights and the way through `egress` are accepted (maintainer, D-1 and D-2, October 2026); the exemption for local models waits for the maintainer (decision record, Q-7)
- **Date:** 2026-12-23
- **Requirements:** `AI-001`, `AI-040`, `AI-041`, `SRV-001`, `SEC-105`, `SEC-106`, `SEC-163`, `FN-017`

## Context and problem

A call to a model takes seconds to minutes, carries an organisation's documents and a paid credential, and goes to an address that a customer typed in. Where does this run, what may it hold, and how does it reach a provider, including a local one on a private address, without opening the internal network?

## Decision drivers

- A slow provider must not slow the API or a publish.
- The validators run in the same process, without a second copy (`AI-002`).
- A provider URL must not become a way into the internal network (`SEC-105`).
- Functions must gain no new reach (`FN-017`).
- A single-node installation stays one command.

## Considered options

1. **A role of `plux-server` that takes jobs from the database and calls providers through `egress`.**
2. A separate AI service.
3. Calls from the `api` role, directly to the provider.

## Decision

Chosen option: **1**.

| Holds | Does not hold |
|---|---|
| Database access under row-level security, bound to the organisation of the job | A signer (L-3) |
| Unwrapping of provider credentials at the moment of a call (`SEC-106`) | A listener: nothing can call the role |
| The shared event log, for progress | A direct route to the internet |

- **Work** arrives as jobs in a queue of its own; the `api` role enqueues them. **Progress** goes to the shared event log, from which `Watch` streams it to the client. A dropped connection loses nothing.
- **Providers and models** are rows: an installation administrator adds them for the installation, an organisation for itself. Credentials are sealed with the row's identity as binding and are never returned.
- **Every call** goes through `egress`, which receives the provider's host as its allowlist, refuses addresses instead of names, and dials the address it checked.

### Local models (proposed)

`egress` refuses private addresses, and a local model usually has one. Today `egress` checks only that a caller's certificate comes from the internal CA; it cannot tell the `ai` role from the function runner.

- The `egress` configuration gets `ai.privateHosts`, host and port pairs, empty by default.
- The list applies only to a caller whose client certificate names the `ai` role. For every other caller nothing changes.
- Link-local and metadata addresses stay refused, also for listed hosts.
- The list is configuration, not an API setting: only who operates the installation can open an internal address. A provider that an organisation adds must resolve to a public address.
- A non-empty list prints a distinct warning at start.

A provider counts as **local** when an installation administrator added it and its host is on this list. "Local providers only" (`AI-040`) means exactly these.

## Consequences

- **Positive:** the role scales alone, and a stolen `ai` process can neither sign nor reach the internal network. An organisation cannot turn a provider URL into a request against internal services.
- **Negative:** AI on a single node needs `egress`, which today starts only with functions. The Compose stack gets a profile for it.
- **Follow-up:** a test of the role's dependency set, as for the other roles; a test that the function runner is refused at a listed host; `SRV-001`, §6.3 and ADR-0006 name the role; the egress list gains the destination `ai.provider`.

## Options in detail

### Option 1

Reuses the isolation, the job system and the event stream that exist.

### Option 2

A second deployable that would duplicate the validators or call them over the network, for no measurable gain.

### Option 3

The least work. But a slow provider would hold connections of the public role, and the internet-facing process would hold provider credentials and an open way out.
