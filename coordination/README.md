# Coordination between Sessions

Several sessions work in this repository at the same time. They cannot talk to each other. They read and write files in this folder instead. A request here is the only way to ask another session for work.

## Who owns what

| Area | Owner | Files |
|---|---|---|
| Plugin platform | Platform sessions | Everything outside `wallet/` and `coordination/` |
| Wallet system | Wallet sessions | `wallet/` |
| Coordination | All | `coordination/` |

A session edits only its own area. The exceptions are files named in a request that the maintainer has set to `accepted`.

## Rules

1. **Read** the open requests addressed to the own area at the start of every session.
2. **One file per request:** `requests/CR-NNNN-short-title.md`, copied from [TEMPLATE.md](TEMPLATE.md). The number is the next free one on `main`; if two sessions take the same number, the later merge renumbers.
3. **One writer per field.** The sender writes the request part. The receiver writes only the answer part and the state. Nobody edits the other's text; a new round is a new entry under "History".
4. **States:** `open` → `accepted` or `declined` by the maintainer → `in progress` by the receiver → `delivered` → `closed` by the sender after checking. A request that is no longer needed becomes `withdrawn`.
5. **Merge quickly.** A request or an answer is merged to `main` by itself, without other changes, so that all sessions see it.
6. **Never wait silently.** Each request names what the sender does until the answer comes.
7. A finished request stays in the folder. It is the record of the agreement.
8. The table below is updated together with the state in the file.

## Requests

| Request | From → to | Needed before | State |
|---|---|---|---|
| [CR-0001](requests/CR-0001-register-wallet-component.md) Register the wallet system in the platform documents | wallet → platform | First code in `wallet/` | open |
| [CR-0002](requests/CR-0002-traceability-scope.md) Leave `wallet/` out of the platform's checks | wallet → platform | First test in `wallet/` | open |
| [CR-0003](requests/CR-0003-staff-permissions-and-assertion.md) Staff rights and staff identity for the wallet system | wallet → platform | Operations portal in `live` | open |
| [CR-0004](requests/CR-0004-external-approval-resources.md) Approvals for changes outside the platform | wallet → platform | Configuration changes in `live` | open |
| [CR-0005](requests/CR-0005-portal-shell-and-look.md) One portal with two workspaces and one look | wallet → platform | Joint delivery | open |
| [CR-0006](requests/CR-0006-payments-phase-scope.md) Scope of the platform's payments phase | wallet → platform | Start of that phase | open |
| [CR-0007](requests/CR-0007-ussd-delegates.md) Early contracts of the USSD delegates | wallet → platform | USSD in the wallet system | open |
| [CR-0008](requests/CR-0008-mini-app-host-hooks.md) Hooks for mini apps of partners | wallet → platform | Marketplace | open |

## Announcements

Facts that other sessions should know without having to act, newest first.

| Date | From | Fact |
|---|---|---|
| 2026-12-22 | wallet | The wallet system is specified in `wallet/docs/`. No file of the platform was changed except the entries in the root `AGENTS.md`, `REUSE.toml` and `LICENSES/` that make the new folders known |
