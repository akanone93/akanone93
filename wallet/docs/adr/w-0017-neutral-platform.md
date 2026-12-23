# W-0017 The plugin platform is neutral; staff access is part of the wallet system

**Status:** Accepted, 2026-12-22 (decision of the maintainer). Replaces [W-0009](w-0009-portals.md), point 1, and [W-0010](w-0010-audit-in-the-wallet.md), point 3.

## Context

The platform builds and delivers plugins for any purpose. The first design let the wallet system use the platform's staff accounts, roles and approval engine, and spoke of payments in places where the platform takes part. The maintainer decided that the platform must not know what a plugin does, whether it is a transfer, a payment or a note-taking app, and that everything beyond plugins and routing is designed anew.

## Decision

1. The platform does four things: build and deliver plugins, run them on the phone, protect what it touches by a declared level, and route calls. It contains no word, field or rule about payments.
2. Device trust and the signed confirmation belong to the platform, because they belong to the phone and to every plugin. The plugin declares what an operation needs: a level of device trust, a confirmation, a sealed call. The platform carries it out for any content.
3. The wallet system treats everything from the platform as evidence to be checked or as a hint, never as a decision.
4. Staff accounts, security keys, rights, roles, approvals and emergency access of the wallet system are a new module, [staff](../modules/staff.md), with a higher level of protection than a tool for building apps needs.
5. The operations portal has its own web origin and its own sign-in with security keys. Staff who also work in Studio may use the same sign-in there: Studio can accept the wallet system as an OpenID Connect provider. The platform does not depend on it.
6. The audit log of the wallet system stands alone. No page joins it with that of the platform.

## Consequences

- An intruder in the platform finds no staff right of the bank, and an intruder in the wallet system finds no right to publish plugins.
- The requests [CR-0003](../../../coordination/requests/CR-0003-staff-permissions-and-assertion.md) and [CR-0004](../../../coordination/requests/CR-0004-external-approval-resources.md) are withdrawn. The platform has less to build.
- The payment fields in the platform's confirmation become a general list of lines ([CR-0009](../../../coordination/requests/CR-0009-general-confirmation.md)). Its planned payments phase needs a new purpose ([CR-0006](../../../coordination/requests/CR-0006-payments-phase-scope.md)).
- The wallet system builds and maintains its own staff access, about one more module.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Shared staff accounts and approvals | One break-in reaches both; the platform would have to know risk classes of a bank |
| Device trust and confirmation in the wallet system | Every other product on the platform would need them again; two sets of keys on one phone |
| The platform as sign-in provider for the wallet system | The more sensitive system would trust the less sensitive one |
