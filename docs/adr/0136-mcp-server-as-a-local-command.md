<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0136. The MCP server is a local command that reads and proposes

- **Status:** Proposed, and parked by the maintainer on 2026-12-24 (decision record, Q-6). Nothing is built from it; it is the starting point if `AI-060` is taken up again
- **Date:** 2026-12-24
- **Requirements:** `AI-060`, `CLI-003`, `CI-007`

## Context and problem

`AI-060` wants external AI agents, such as a coding assistant in an editor, to read apps and propose changes through the Model Context Protocol (MCP). Where does this server run, whose rights does it have, what may it do, and is a dependency worth it?

## Decision drivers

- The same validated, reviewable path as Plux's own AI.
- No new public attack surface before 1.0.
- Standard library first ([dependencies.md](../engineering/dependencies.md) §1).

## Considered options

1. **`plux mcp`, a command over standard input and output, on the standard library.**
2. The same command on the official Go SDK.
3. A remote endpoint on the server.
4. No MCP server in 1.0.

## Decision

Chosen option: **1**.

- The agent starts `plux mcp` on the developer's machine. It uses the token of `plux login` and so has exactly that person's rights, less what a restriction removes (`GOV-006`).
- **Tools that read:** list apps, plugins and documents; get a document; get the index and the details of widgets and actions; validate operations.
- **One tool that writes:** `propose_changes`, with the operations of [ADR-0017](0017-ai-generation.md). The result is a proposal under the rules of [ADR-0135](0135-ai-output-is-a-reviewed-proposal.md), marked with the agent's name.
- **There is no tool to accept, publish, approve, deploy or read a secret.** The answer to `propose_changes` is a link to the review in Studio.
- The command supports tools only, over standard input and output: a JSON-RPC loop with few methods. It states the protocol revisions it speaks and refuses others.

It needs `ai.use`, but no configured provider: the agent brings its own model.

## Consequences

- **Positive:** nothing listens on a network, no OAuth flow and no dependency are added, and an external agent cannot do more than Plux's own AI.
- **Negative:** the protocol changes several times a year, and Plux has to follow by itself. Agents that run in the cloud cannot connect.
- **Follow-up:** a manual check with two common clients. A remote endpoint is a decision for after 1.0.

## Options in detail

### Option 1

The smallest surface. The part of the protocol it needs is small enough to own, as with Plux's Redis client.

### Option 2

`modelcontextprotocol/go-sdk` v1.9.1 is maintained and follows the protocol. Its `go.mod` names eight direct modules, among them an OAuth and a JWT library that this command does not need. It becomes the better choice when the remote endpoint is built.

### Option 3

Reaches cloud agents. It needs an OAuth authorisation server for third parties and opens a public endpoint shortly before the penetration test (`SEC-191`).

### Option 4

Allowed, since `AI-060` is a `SHOULD`. But the operations and proposals exist anyway, and the command adds little on top.
