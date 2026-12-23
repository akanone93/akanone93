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
5. **Merge quickly.** A request or an answer is merged to `main` by itself, on a branch `docs/cr-nnnn` and without other changes, so that all sessions see it.
6. **Never wait silently.** Each request names what the sender does until the answer comes.
7. A finished request stays in the folder. It is the record of the agreement.
8. The table below is updated together with the state in the file.
9. **Inside the wallet system** the same rules hold between two packages of its [build plan](../wallet/docs/build-plan.md): sender and receiver are named as `wallet W2-03` and `wallet W1-09`. The receiver is the session that works on a step of that package, or the next one that does. A request that only asks for something the module file already promises needs no decision of the maintainer.

## Requests

| Request | From → to | Needed before | State |
|---|---|---|---|
| [CR-0001](requests/CR-0001-register-wallet-component.md) Register the wallet system in the platform documents | wallet → platform | First code in `wallet/` | open |
| [CR-0002](requests/CR-0002-traceability-scope.md) Leave `wallet/` out of the platform's checks | wallet → platform | First test in `wallet/` | open |
| [CR-0003](requests/CR-0003-staff-permissions-and-assertion.md) Staff rights and staff identity for the wallet system | wallet → platform | — | withdrawn |
| [CR-0004](requests/CR-0004-external-approval-resources.md) Approvals for changes outside the platform | wallet → platform | — | withdrawn |
| [CR-0005](requests/CR-0005-portal-shell-and-look.md) One look for Studio and the portals of the wallet system | wallet → platform | Joint delivery | open |
| [CR-0006](requests/CR-0006-payments-phase-scope.md) No payments in the core of the platform | wallet → platform | Start of that phase | open |
| [CR-0007](requests/CR-0007-ussd-delegates.md) USSD: secret input and delegates | wallet → platform | USSD in the wallet system | open |
| [CR-0008](requests/CR-0008-mini-app-host-hooks.md) Mini apps: functions of the host app | wallet → platform | Marketplace | open |
| [CR-0009](requests/CR-0009-general-confirmation.md) General confirmation with evidence for the application | wallet → platform | Confirmation with finger or face | open |
| [CR-0010](requests/CR-0010-sealed-calls.md) Sealed calls of data sources and actions | wallet → platform | Simpler service plugins | open |
| [CR-0011](requests/CR-0011-signals-for-the-watch.md) Signals for an independent watch | wallet → platform | Watch in `live` | open |

## Announcements

Facts that other sessions should know without having to act, newest first.

| Date | From | Fact |
|---|---|---|
| 2026-12-22 | maintainer, through wallet | The plugin platform is a general tool for every application, financial or not. It builds and delivers plugins (approvals of releases, gradual rollout, comparison of variants), gives a fast and secure mobile experience, applies as much protection as the security level asks (hardware keys, DPoP, attestation, signed confirmation), runs logic as WebAssembly written in Rust, and will offer USSD and mini apps. It does not know what a plugin does ([ADR W-0017](../wallet/docs/adr/w-0017-neutral-platform.md)) |
| 2026-12-22 | wallet | The backend of the wallet system is written in Rust. The platform stays in Go. Endpoints that are needed only so that both work together are built in `wallet/` |
| 2026-12-22 | wallet | The wallet system is specified in `wallet/docs/`. No file of the platform was changed except the entries in the root `AGENTS.md`, `REUSE.toml` and `LICENSES/` that make the new folders known |
