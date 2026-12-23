# W-0002 One backend program with roles; no broker, no workflow product

**Status:** Partly replaced, 2026-12-22. Points 1 and 3 on programs are replaced by [W-0015](w-0015-cells-and-parts.md), the language by [W-0014](w-0014-backend-in-rust.md). Modules, transactions, outbox and jobs stay as decided here

## Context

The backend has 30 modules. A payment touches ledger, limits, risk, wallets and events, which must agree at every moment. Banks run the product on their own servers, often with a small team. Installations range from three small machines to many nodes for many institutions.

## Decision

1. The backend is one Go program, `wallet-server`, with roles chosen by configuration ([architecture](../architecture.md) §2). Modules are packages with a published interface, their own database schema and their own database role.
2. Changes of state, audit and events are written in one transaction. Events are delivered from an outbox table.
3. Background work and multi-step flows use durable jobs in PostgreSQL with recorded steps. There is no message broker and no workflow engine.
4. Connectors are separate programs ([W-0007](w-0007-connectors-out-of-process.md)).

## Consequences

- An internal payment is one database transaction. No protocol is needed between ledger and movement.
- A bank operates PostgreSQL, object storage and one program. Every flow can be tested in one process with a simulated clock.
- The boundaries between modules exist in code only, so automatic checks of imports and database rights are mandatory (`ARC-003`, `ARC-004`).
- A module can later become a separate service, because others use only its interface and its events.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Microservices | Distributed transactions for money, many deployments for a bank to run, slower tests |
| Kafka or a similar broker | A second system of record to operate and secure; the volume of [quality](../quality.md) does not need it |
| A workflow product | Another stateful system; recorded steps in PostgreSQL cover the need and can be crash-tested completely |
