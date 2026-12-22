# W-0008 Rules are structured data, not expressions or scripts

**Status:** Accepted, 2026-12-22

## Context

Fees, limits, commission, risk rules, approval rules and movement definitions are changed by staff. They decide about money. Staff must understand them, and the system must find mistakes before they act.

## Decision

1. Every rule is a document with fixed fields: conditions (`field`, `operator`, `value`, joined by `all`, `any`, `not`), a result, dates and an owner. The list of fields and operators is part of the schema.
2. No free expressions, scripts or uploaded code decide about money.
3. Each kind of rule has checks for gaps, overlaps and contradictions, a trial over past movements, and approval by a second person.

## Consequences

- The portal can show and edit rules as forms and explain why a rule applied.
- Completeness can be proven, for example that exactly one fee rule fits every case.
- A need that the fields cannot express leads to a change of the schema and a release. This is intended: such a need deserves a review.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Expression language (CEL, Lua, the platform's own) | Powerful, but gaps and contradictions cannot be found; hard for staff; a new attack surface |
| Rules in program code | Every change of a fee would be a release |
