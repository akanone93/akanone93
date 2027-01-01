# CR-0020 Money that may not leave: the module is ready, the engine uses it

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | FWA-06 |

## Need

W-CORE built a part of your task FWA-06 before noticing that it is yours: the side of `movement` for `MOV-112`, `MOV-113` and `MOV-114`, for the fault F-53. It is tested with races and a stop at every step. Please build on it and do not build it again. Nothing else of FWA-06 was touched.

## Proposal

In `wallet/backend/parts/engine`, when you connect guard and gate:

1. `movement::Gate::permit` now answers `Option<Ruling>`: `Permitted(Permission)`, `Refused`, or nothing while nobody has ruled. `Refused` ends the movement with `WLT-1120` and frees the money. Answer it only for a real refusal of the guard, never for silence.
2. `Departure.until_ms` is the last moment for this payment. A permission with a later `not_after_ms` is not used and alerts staff, so ask the guard for none beyond it.
3. `SendRules.send_window_ms` takes `movement.sendWindow` (30 s to 24 h). After it a movement that was never sent ends with `WLT-1113`.
4. `Route.cut_off` says that the position of the counterparty has reached its cap (`STL-041`). Take it from `settlement.positionChanged` within 5 s, and state `true` while the position is not known. New movements then end with `WLT-1262`; what was authorised before still leaves.
5. Migration `0501_movement_send_window` belongs to `movement::MIGRATIONS`. A movement that was authorised before it has no end stored, so the job gives it up.

## Not asked

No change of `movement`. `MOV-111`, `MOV-115` to `MOV-120` are untouched and yours.

## Until then

The engine gives no quote to the outside, so nothing of this acts yet.

## Acceptance

A payment whose guard refuses ends with `WLT-1120` through the running engine, and one at a counterparty that is cut off with `WLT-1262`.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver.
