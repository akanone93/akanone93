# W-0001 One repository; the wallet system depends on the platform, never the reverse

**Status:** Accepted, 2026-12-22

## Context

The plugin platform delivers and protects screens and logic. The wallet system holds customers, money and financial services. Both are sold together. The platform must stay usable without the wallet system. Several sessions work on both at the same time and cannot talk to each other.

## Decision

1. Both live in this repository. The wallet system is the folder `wallet/`, with its own documents, Rust workspaces, Dart packages and web workspace.
2. Code in `wallet/` uses the platform only through published network contracts, published packages and documents. No file outside `wallet/` imports from it or needs it to build, test or run.
3. Work that is needed in the platform is written down as a request in `coordination/requests/` and done by the sessions that own the platform.
4. The wallet system pins the platform version it was tested with. A contract suite runs against that version.

## Consequences

- One review process, one set of standards, one history. A change that touches a contract can be read together with both sides.
- The platform can be released and sold alone; a check in CI builds it with the folder `wallet/` removed.
- CI must know both parts and run only what a change affects.
- Licences differ by folder and are fixed in `REUSE.toml`.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Two repositories | Contract changes need two reviews and versions that must be matched by hand; sessions would lose the common documents |
| Wallet functions inside the platform server | The platform is defined as holding no customers and no money (platform specification §3.2). Mixing both would put personal data and money into a system that also runs for other kinds of apps, and would make every platform release a release of the ledger |
