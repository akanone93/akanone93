# CR-0021 Modules learn how a payment at a network stands

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | FWA-10, remainder; FWA-15 |

## Need

Three calls of the modules to connectors need what only the engine holds: the payment key under which the network knows a movement, its reference and its amount. Today they are refused.

## Proposal

In `wallet/backend/modules/movement` and `parts/engine`:

1. An operation for modules, read only: for a movement of its own purpose, the payment key, the reference of the partner, amount, connector and state. Callers: `payments` (`biller.GetPayment`) and `transfers` (`network.RequestReturn`). A module gets a movement only if the movement belongs to its products; otherwise "not found".
2. `risk.Decide` takes one more fact, `receiver_register`: `clear`, `suspected` or `unknown`. `transfers` already asks the register of a network before the quote (`TRF-084`). `unknown` is never `clear`.
3. The engine calls `books::Packs` after each daily proof, so that the pack for a failed institution exists every day (`WAL-093`).

## Not asked

No change of states, holds or postings. Nothing in `guard`.

## Found in your area and changed

`parts/engine/tests/e2e/world.rs`: the settings of the test now hold the document `institution`. This is the failure named at the end of CR-0014. Please keep the line when you merge.

## Until then

The three calls stay refused; a customer sees the state of the movement itself.

## Acceptance

A biller that answers `GetPayment` with "paid" shows its receipt number in `payments.GetBill`, and a module that asks for a movement of another product gets "not found".

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver.
