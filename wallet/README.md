# Wallet System

A complete wallet and super-app product for banks and licensed payment providers, built on the Plux plugin platform in the same repository. The wallet system holds the customers, the ledger, the wallets and every financial service. The plugin platform delivers the screens and logic of those services to phones and USSD handsets as signed plugins, and protects every call.

| Question | Where the answer is |
|---|---|
| What is built, for whom, and what is not | [docs/overview.md](docs/overview.md) |
| Rules that apply to every module | [docs/principles.md](docs/principles.md) |
| Services, data stores, request paths, technology | [docs/architecture.md](docs/architecture.md) |
| Which module does what, and what it depends on | [docs/module-map.md](docs/module-map.md) |
| How requirements are written, identified and checked | [docs/conventions.md](docs/conventions.md) |
| How the wallet system and the plugin platform connect | [docs/platform-integration.md](docs/platform-integration.md) |
| Speed, availability, capacity, maintainability | [docs/quality.md](docs/quality.md) |
| Security baseline and threat model | [docs/security.md](docs/security.md) |
| How each requirement is proven | [docs/testing.md](docs/testing.md) |
| Build order and work packages for agents | [docs/build-plan.md](docs/build-plan.md) |
| Shared types, errors, events, connector contracts | [docs/contracts/](docs/contracts/) |
| Requirements of each module | [docs/modules/](docs/modules/) |
| Country rules | [docs/countries/](docs/countries/README.md) |
| Portal look, components and pages | [docs/ui/](docs/ui/README.md) |
| Decisions and their reasons | [docs/adr/](docs/adr/README.md) |
| Words | [docs/glossary.md](docs/glossary.md) |
| Requests between parallel sessions | [../coordination/](../coordination/README.md) |

**State:** specified, not yet implemented. Implementation status lives only in the `Status` column of each requirement row.

**Reading order for a new session:** `AGENTS.md`, `WORKLOG.md`, the open requests in `../coordination/`, then the work package to be built and the files it names. Nothing else is needed to start.
