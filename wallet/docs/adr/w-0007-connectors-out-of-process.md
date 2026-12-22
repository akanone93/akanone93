# W-0007 Connectors are separate programs with simulators and a conformance suite

**Status:** Accepted, 2026-12-22

## Context

Every bank has other systems around it. Connectors are written by different teams, change often, hold credentials to critical systems, and handle data of unknown quality.

## Decision

1. A connector is its own program with its own identity and credentials. It speaks the contract `connector.v1` ([connectors](../contracts/connectors.md)) over an encrypted, mutually authenticated connection.
2. Only the part `connector` talks to connector programs.
3. Every connector type has a simulator that can be slow, fail, repeat and lose answers, and a conformance suite. A connector is used in `live` only with a passed report for its exact version.

## Consequences

- A fault, a memory leak or a stolen credential of one connector does not reach the ledger or the personal data. A connector program that moves money needs the permit of the guard for every request ([W-0015](w-0015-cells-and-parts.md)).
- A bank's team can use its own language and release schedule.
- Development and tests need no bank system.
- One more network step: about 2 ms within a zone.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Connectors as packages in the backend | Foreign code next to the ledger; every change needs a release of the whole backend |
| Connectors as WebAssembly functions of the platform | Bank protocols need long-lived connections, client certificates and files, which the sandbox forbids on purpose |
