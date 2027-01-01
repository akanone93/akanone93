# CR-0022 Events of movement and identity reach their receivers

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | RUN-01, FWA-11 |

## Need

`modules/movement/src/events_out.rs` and `modules/identity/src/tell.rs` name no receiver: `subscribers = []`. No module of
the cell hears how a payment ended or that a phone was removed (`ARC-106`). The receivers are built, believe the sender
(`kit/request/src/table.rs`) and are tested with samples; the missing pairs stand in `wallet/registers/parts/events.tsv`.

## Proposal

1. `movement`, types with `.v1`:

| Receiver | Types |
|---|---|
| `agents` | `movement.completed`, `.failed`, `.refused`, `.cancelled`, `.expired`, `.linked` |
| `payments`, `merchants`, `marketplace`, `savings` | the same six |
| `transfers` | the same six and `movement.pending`, `movement.held`, `movement.awaitingApproval` |
| `onboarding`, `lending` | `movement.completed` |
| `support` | `movement.completed`, `movement.failed`, `movement.linked` |
| `risk` | what risk.md §7 names |

2. `identity`: `merchants` gets `identity.deviceRemoved`; `onboarding` gets `identity.deviceRegistered` and `identity.pinChanged`;
   `risk` what its document names.
3. The program of the engine delivers them: `common.delivers::<MovementEvent>(&database, &alerts)`, as `parts/service` does.
4. New since today: a program tells `reporting` once a minute up to when its events have arrived
   (`EventService/DeliveredUpTo`, `docs/contracts/events.md` §2). It happens by itself for every module that names
   `reporting` as a receiver. With `"reporting" => ["movement.completed.v1", …]` the data sets `movements`, `payments`,
   `cash`, `agent_cash` and `merchant_payments` can be filled; say which types you will send, W-CORE writes the mapping.
5. Take the lines off `events.tsv`; the test `events` of the crate `standing` asks for it.

## Not asked

No change in a receiver. `events.receivers` of the installation is written by `walletctl`.

## Until then

Receivers ask `movement` for the state where a person waits (`ARC-099`). Operational reports of payments stay empty.

## Acceptance

`cargo test -p standing --test events` without the lines, and a test of the running engine whose `movement.completed`
reaches `transfers`.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered
