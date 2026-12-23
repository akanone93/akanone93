# W-0009 Two portals, one look, one kit

**Status:** Accepted, 2026-12-22. Point 1 (one origin and one sign-in with Studio) is replaced by [W-0017](w-0017-neutral-platform.md)

## Context

Bank staff build plugins in Studio and serve customers in the wallet system. Companies and merchants work on a computer with files and approvals. A portal standard was supplied for the look and structure.

## Decision

1. **Operations portal** for staff: served by `wallet-server` in the role `portal` under the path `/ops` of the same web origin as Studio. One sign-in, one switch between the two workspaces.
2. **Business portal** for companies and merchants: a separate web origin, a separate role, the customer sign-in. It never shares a session, cookie or origin with staff.
3. Both use the stack and look of [the portal standard](../ui/portal-ui-standard.md) with the additions in [portal-ui-extensions.md](../ui/portal-ui-extensions.md). Shared components live in `wallet/portal/kit`.
4. The toolchain is Bun, as in Studio.
5. Studio moves to the same look when its present work is finished; the request is [CR-0005](../../../coordination/requests/CR-0005-portal-shell-and-look.md).

## Consequences

- Staff see one product. A person without a right for one workspace does not see it.
- An attack on the public business portal does not reach staff sessions.
- Until Studio has moved, the two workspaces look different.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Operations pages inside the Studio code | Two teams of sessions would change the same files; Studio could no longer be sold alone |
| One portal for staff and companies | Public access to an origin that carries staff sessions |
