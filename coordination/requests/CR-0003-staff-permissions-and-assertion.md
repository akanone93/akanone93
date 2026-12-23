# CR-0003 Staff rights and staff identity for the wallet system

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | withdrawn |
| Needed before | Operations portal in `live` (package W3-08) |

## Need

Staff sign in once and work in both workspaces. Accounts, roles, custom roles, second factor and security keys exist in the platform. The wallet system needs its own rights in the same roles, and a safe way to know who is calling. Requirements `PLT-050` to `PLT-054`.

## Proposal

1. **Permission catalogue.** Rights that start with `wallet.` can be registered by an installation from a file (name, area, text, whether a step-up is needed). They appear in `GovernanceService.ListPermissions`, can be put into custom roles, and are returned by `GetEffectivePermissions`. The platform gives them no meaning of its own.
2. **Delivered roles.** The registration file may bring roles, for example `support_agent`, `finance_controller`. The list is in `wallet/docs/modules/operations.md`.
3. **Staff token.** A new operation `IdentityService.IssueServiceToken(audience)` for a signed-in staff session returns a signed JWT for one registered audience: `iss`, `aud`, `sub` (user ID), `org`, `sid`, `acr`, `auth_time`, `stepup_at`, `exp` (60 s), `jti`; signed with a key from the published key set. No rights in the token; the wallet system reads them with `GetEffectivePermissions` and `WatchPermissions` using a service credential with only this right.
4. **End of session.** An event or a watch stream for ended sessions and changed rights, so that the 30 s of `PLT-051` can be kept.

## Not asked

No customer data, no wallet role logic and no wallet page in the platform.

## Until then

The wallet role `portal`, on the same web origin, calls `GetCurrentUser` and `GetEffectivePermissions` with the session it has received, at most every 30 s per session. Tests use the local adapter.

## Acceptance

The contract suite signs in a staff member, issues the token, checks signature, audience and expiry, takes away a right and sees the refusal within 30 s, and ends the session with the same result.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-22 | wallet | Withdrawn. The platform stays neutral ([ADR W-0017](../../wallet/docs/adr/w-0017-neutral-platform.md)); the wallet system has its own accounts, rights and sign-in for staff ([staff](../../wallet/docs/modules/staff.md)). Nothing of this request needs to be built. For one sign-in in Studio see CR-0005 |
