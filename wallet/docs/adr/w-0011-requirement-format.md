# W-0011 Format of requirements

**Status:** Accepted, 2026-12-22

## Context

The product is built by AI agents in parallel sessions with limited context. Studies of agent work and of requirement quality agree on three points: small files with one topic, unambiguous and testable sentences, and a status that only a passing test can change. The platform's specification is one large file, which its tools read.

## Decision

1. One file per module with a fixed order of sections ([conventions](../conventions.md)). A session reads its module, the shared contracts and nothing else.
2. Sentences follow EARS (Easy Approach to Requirements Syntax). The set follows the structure and quality criteria of ISO/IEC/IEEE 29148.
3. Every row has an ID, verification methods, a risk level and a status. Acceptance examples use Given, When, Then with concrete values.
4. All requirements have the same priority. The build order is in [build-plan](../build-plan.md) and follows technical dependency.
5. The tool `reqcheck` compares requirements, tests and names. It is the first thing built.

## Consequences

- Requirements of the wallet system are not checked by the platform's `reqtrace`. The platform's tool must skip `wallet/` ([CR-0002](../../../coordination/requests/CR-0002-traceability-scope.md)).
- Some facts appear in tables that a reader must combine. The fixed order of sections makes this quick.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Rows in the platform's `docs/requirements.md` | Several sessions would edit one very large file; the wallet system would become part of the platform's scope |
| User stories in a tracker | Not versioned with the code, not checkable |
