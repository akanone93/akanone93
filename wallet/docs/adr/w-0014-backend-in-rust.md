# W-0014 The whole new backend is written in Rust

**Status:** Accepted, 2026-12-22 (decision of the maintainer)

## Context

The wallet system holds money and personal data and must stay safe against attackers who find memory faults and logic faults with the help of machines. It must also be fast on small installations. The plugin platform is written in Go and works.

## Decision

1. Every program of the wallet system is written in Rust: the backend, the guard, the PIN service, the watch, the delivered connectors, the simulators and the tools.
2. An endpoint that is needed only so that platform and wallet system can work together is part of the wallet system and therefore also written in Rust.
3. The plugin platform stays in Go. Its sessions are not asked to change their language.
4. Unsafe code is forbidden in every own crate. Libraries with unsafe code are listed with their reason in [W-0013](w-0013-dependencies.md).
5. The type system carries the rules: money, personal values, secrets and proven approvals are types of their own, so that a forbidden use does not compile (`ARC-091`).
6. Connectors written by a bank's own team may use another language. They stand behind the contract and are treated as foreign.

## Consequences

- No garbage collector: short and even answer times, and about 20 MB of memory for each program at rest. This makes it affordable to run every module as a process of its own ([W-0015](w-0015-cells-and-parts.md)).
- A whole class of faults (use after free, overflow, data races) cannot occur in own code.
- Building takes longer than in Go. The workspace is split so that a change in one module builds in under one minute; CI keeps compiled libraries.
- Fewer developers know Rust. The work is done mostly by agent sessions, for which the strict compiler is a second reviewer.
- The library for ConnectRPC in Rust is maintained by the project itself and passes its conformance suite, but has not reached version 1.0. It is used behind an own thin layer; gRPC over `tonic` is the replacement if it is abandoned.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Go, as in the platform | Memory-safe too, but with pauses, larger programs, weaker types: a personal value in a log or an unproven approval would be found by a test at best, not by the compiler |
| Java or Kotlin | Large run time with many ways to load and run foreign code; more memory for each process |
| C++ | Fast, but memory faults are the most common way in |
| Rust only for ledger and guard, Go for the rest | Two sets of libraries, tools and habits in one product; types of money and proofs would end at the border |
