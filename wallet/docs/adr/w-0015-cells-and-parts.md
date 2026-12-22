# W-0015 Cells and parts: a break-in must be worth nothing

**Status:** Accepted, 2026-12-22. Replaces [W-0002](w-0002-modular-monolith-roles.md), points 1 and 3; adds to [W-0003](w-0003-database-pair-per-institution.md).

## Context

The first design was one backend program with roles. Its boundaries between modules existed in the code only. An attacker who runs code inside such a program owns every module in it, every right of its database user and every key it may use. Attackers now find and use faults within hours, with the help of artificial intelligence. The maintainer's demand: assume that a module is taken, look at the damage, and design so that no ability to do damage is left.

## Decision

1. The system is cut into **parts**: programs with one identity, one set of rights and one set of secrets each ([architecture](../architecture.md) §4). Every module runs in its own process, except those that share one database transaction for a movement (ledger, wallets, movement, pricing-limits, settlement).
2. What can be reached from outside owns nothing. What owns something cannot be reached from outside.
3. The **guard** is a separate program with own code, database, key and administrators. Without its permit no connector program lets money out. It checks the signature of the person itself.
4. The **watch** is a separate installation. It computes money and rights again from proofs, and can only take power away.
5. An installation consists of **cells**: one institution, one environment, nothing shared at run time. The levels `shared`, `own` and `dedicated` fix what machines and servers a cell shares.
6. Programs, machines, identities and keys are short-lived and replaced from the release line.
7. The worst case of every part, key, person and supplier is written down with numbers in the [breach analysis](../breach-analysis.md) and played in a test.

What stays from W-0002: modules with interfaces and own schemas; state, cause, audit and events in one transaction; events from an outbox table; durable jobs in PostgreSQL; no broker and no workflow product.

## Consequences

- About 30 small programs in a cell instead of one. They are built from one workspace, started from one description, and need three machines for a small bank.
- A call between modules crosses the network and costs about 0.3 ms. The path of a payment has at most six such calls.
- Guard and watch are written from their own specification by sessions that did not write the engine (`VER` rules on independence in [testing](../testing.md)).
- An internal payment is still one database transaction.
- Work on the wallet system cannot fix a live part by hand: there is no shell. Diagnosis uses telemetry, records and a copy.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| One program with roles, plus more checks | One fault gives all abilities of the program |
| A service for every module, including ledger, limits and movement | A movement would need a distributed transaction; more ways to be half done |
| Confidential computing (encrypted memory) as the main protection | Protects against the operator of the machine, not against a fault in the program. It is used where available as an additional layer |
| Approval of payments by several servers with parts of one key | The parts would run the same code and trust the same data; a second, independent judgement is worth more than a second signature |
