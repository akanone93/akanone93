# CR-0016 The engine and identity send their events

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-ENGINE |
| Date | 2026-12-31 |
| State | open |
| Needed before | FWA-11 |

## Need

`movement`, `pricing-limits` and `identity` write events that nobody receives: their programs do not call `common.delivers`, and their `published!` lists name no receivers. The receivers in `service` and `risk` are ready since `25afe6c0c` and are tested against a sent event (`parts/service/tests/news.rs`). Without the events a purchase stays open until `payments` asks again, a cash service of an agent never ends, and an assisted customer never counts as active.

## Proposal

1. The engine calls `common.delivers::<movement::MovementEvent>` and the same for `pricing-limits`; the program of sign-in calls it for `identity`. `parts/service/src/setup.rs` and `parts/risk/src/setup.rs` show how.
2. Receivers in `published!`, only as the documents name them:

| Sender | Receiver | Events |
|---|---|---|
| `movement` | `payments`, `transfers`, `agents` | `movement.completed`, `failed`, `refused`, `cancelled`, `expired` |
| `movement` | `support` | `movement.completed`, `movement.linked` |
| `movement` | `onboarding` | `movement.completed` |
| `movement`, `pricing-limits`, `identity` | `risk` | those of its row in `modules/risk.md` |
| `identity` | `onboarding` | `identity.pinChanged`, `identity.deviceRegistered` |
| `identity` | `merchants` | `identity.deviceRemoved` |

3. The engine receives the events that `risk` sends to `movement` (`common.receives`).
4. Each pair that is connected leaves `registers/parts/events.tsv`; the test `events` of `standing` says which.

Two things to know: `movement.completed` must go out in the transaction that ends the movement, and an event without `quoteId` (money from outside) is accepted and changes nothing in the five modules.
