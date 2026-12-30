<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Formal models

The models of [testing](../docs/testing.md) §5.5 in TLA+. They are written from the documents, not from the code. The checker goes through every order of steps within the bounds of a configuration.

| Model | State |
|---|---|
| `Movement` | Built |
| `Settlement` | Built |
| `Hold`, `Service` | Not yet built |

## Use

The checker is `tla2tools.jar` of the release `v1.7.4` of `tlaplus/tlaplus` on GitHub, SHA-256 `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`. It is not in the repository. The hash was taken from the downloaded file; the release page could not be read to compare it.

```sh
make -f mk/wallet-models.mk wallet-models TLA_JAR=<path of tla2tools.jar>
```

| Configuration | Must |
|---|---|
| `<Model>.cfg` | Hold: normal run, below two minutes |
| `<Model>_wrong_<mistake>.cfg` | Be refused with the message in its line `REFUSED WITH`: one deliberate mistake |
| `<Model>_open_<point>.cfg` | Be refused in the same way: the documents taken to the letter, see below |
| `<Model>_large.cfg` | Larger bounds; not run by the target, and not yet searched to the end |

## `Movement`

Two instances of the engine, one key used any number of times, two crashes, one claim taken over from an instance that still runs, internal and outbound movements, a network that decides, stays silent or contradicts itself.

| Property | Requirement |
|---|---|
| `OneMovementPerKey` | `MOV-011`, `MOV-030` |
| `OneEffect` | `MOV-015`, `MOV-021`, `MOV-027` |
| `Reserved`, `FreeAgain`, `WithinFunds` | `MOV-020`, `MOV-023`, `MOV-029`, `MOV-113`; [movement](../docs/modules/movement.md) §3 |
| `ProofBeforeRelease`, `Covered`, `PaidOnce` | `MOV-020` to `MOV-024` |
| `StoredBeforeSent` | `MOV-020`, `MOV-111` |
| `StepsOfTheTable`, `FinalStays` | `MOV-016`, `MOV-017` |
| `EndsOrIsSeen`, `ExecutedIsBooked`, `ConflictIsReported` | `MOV-061`, `MOV-063`; `MOV-024`; `MOV-026` |

Not in this model: cash, claims, captures and `service_step`, connected mode, the end of a hold by time, the decision of staff under `MOV-025`, and the content of proofs. The step from `authorised` to `expired` therefore never occurs. The normal run shows no more than these bounds; `VER-044` asks for three objects.

## `Settlement`

Three lines, up to four batches, two attempts each: cut-off, payout, a stop between any two steps, a repeat under the same key, an unknown outcome, a new attempt, and `failed` to `carried` with the amount taken by the next batch. The normal run finds 737,417 distinct states (2,558,580 generated).

| Property | Requirement |
|---|---|
| `NoLinePaidTwice` | `STL-010`, `STL-022`, `STL-023` |
| `NoLineLost` | `STL-010`, `STL-016`, `STL-017`, `STL-024` |

Deliberate mistakes: an unknown outcome taken for a failure (`Settlement_wrong_unknown.cfg`), and a batch carried while its payout is under way (`Settlement_wrong_carry.cfg`). Not in this model: reserve, debt, fees, the delay, holds, the decision of people and returns.

## Open points

**1. "Not known" can be taken as proof too early.** Shown by `Movement_open_waiting.cfg`. [Connectors](../docs/contracts/connectors.md) §6 rule 5 accepts the answer when `not_found_after` has passed since `last_sent_at` and `not_after` has passed. The attempt is stored before it is sent, and the gate lets a request out until `not_after`. Shortest trace:

1. The movement is `authorised`; the permit is there; the attempt is stored and the movement is `dispatched`.
2. The sending is delayed. The gate lets the request out just before `not_after`.
3. `not_after` passes. `not_found_after` since the stored attempt has passed as well. An enquiry answers "not known", and this counts as `not_executed`.
4. The network executes the request that was on its way.
5. The engine sets `failed` and releases the hold. The money has left, and nothing is reserved.

`Movement.cfg` holds because its waiting time counts from `not_after` (`WaitFromWindow = TRUE`). This is stricter than the document and needs a decision. Counting from the time at which the gate says that it sent the request should serve as well; that is not modelled. `MOV-022` and `CNX-016` do not name `not_after` at all; `Movement_wrong_proof.cfg` shows the same loss for them.

The next two points were found by reading. No model shows them yet.

**2. A hold can end while the outcome is unknown.** `MOV-029` and `MOV-106` say that such a hold must not end by time. `LED-033` ends every hold at its expiry, and `LED-036` allows prolonging only up to `ledger.holdMaxLifetime`. An engine that stands still beyond the expiry cannot prolong in time either.

**3. `authorised` in connected mode.** `MOV-040` allows a cancellation, and `MOV-113` demands `failed` after `not_after`, while a movement is `authorised`. With an internal movement in connected mode this is still the state after the first posting, when `WAL-029` forbids both ends.
