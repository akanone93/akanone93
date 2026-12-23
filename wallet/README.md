# Wallet System

A complete wallet and super-app product for banks and licensed payment providers. The wallet system holds the customers, the ledger, the wallets and every financial service, and is written in Rust. It uses the plugin platform in the same repository as a tool: the platform delivers the screens and logic of the services to phones and USSD handsets as signed plugins, without knowing what they do.

It is built for the day on which an attacker is inside: many small parts, none of which can do serious harm alone, an independent watch that keeps the evidence, and a recovery that plays the genuine payments again from their proofs.

| Question | Where the answer is |
|---|---|
| What is built, for whom, and what is not | [docs/overview.md](docs/overview.md) |
| Rules that apply to every module | [docs/principles.md](docs/principles.md) |
| The whole system: parts, cells, data stores, request paths, technology | [docs/architecture.md](docs/architecture.md) |
| What every part could do in the hands of an attacker | [docs/breach-analysis.md](docs/breach-analysis.md) |
| Damage report, rebuilding, service levels, drills | [docs/recovery.md](docs/recovery.md) |
| Which module does what, and what it depends on | [docs/module-map.md](docs/module-map.md) |
| How requirements are written, identified and checked | [docs/conventions.md](docs/conventions.md) |
| How Rust code is written | [docs/rust-standards.md](docs/rust-standards.md) |
| How the wallet system and the plugin platform connect | [docs/platform-integration.md](docs/platform-integration.md) |
| Speed, availability, capacity, maintainability | [docs/quality.md](docs/quality.md) |
| Security baseline and threat model | [docs/security.md](docs/security.md) |
| How each requirement is proven | [docs/testing.md](docs/testing.md) |
| Build order in steps for agent sessions, and the texts for starting them | [docs/build-plan.md](docs/build-plan.md) |
| What was done in each step | [notes/](notes/TEMPLATE.md) |
| Open decisions, closed waves | [WORKLOG.md](WORKLOG.md) |
| Shared types, errors, events, proofs, connector contracts | [docs/contracts/](docs/contracts/) |
| Requirements of each module | [docs/modules/](docs/modules/) |
| Country rules | [docs/countries/](docs/countries/README.md) |
| Portal look, components and pages | [docs/ui/](docs/ui/README.md) |
| Decisions and their reasons | [docs/adr/](docs/adr/README.md) |
| Words | [docs/glossary.md](docs/glossary.md) |
| Requests between parallel sessions | [../coordination/](../coordination/README.md) |

**State:** specified, not yet implemented. Implementation status lives only in the `Status` column of each requirement row.

**Reading order for a new session:** `AGENTS.md`, `WORKLOG.md`, the open requests in `../coordination/`, §2 to §4 of the [build plan](docs/build-plan.md), then the entry of the step and the files that its package names. Nothing else is needed to start.
