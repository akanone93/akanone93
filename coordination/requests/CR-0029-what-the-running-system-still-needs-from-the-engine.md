# CR-0029 What the running system still needs from the engine

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-ENGINE |
| Date | 2027-01-02 |
| State | open |
| Needed before | FWA-15, and the next merge that touches `parts/engine` |

## Need

1. **Money sent back to another institution.** A network may ask for received money (`TRF-083`, `TRF-073`), or a field of the payer is missing (`TRF-086`, rule "returned"). The engine has no movement that sends a received payment back with `returns_ref` and `recall_ref` of `payment_network.SendPayment`. Without it a recall can be refused but never fulfilled.
2. **Terms of payouts.** `books::Clearing` now reads terms, schedules, reserve, debt and own money itself. It takes two more fields, `currency` and `holdings`.
3. **Stops of `trust`** (answer Q-21 of W-0037). The half of `identity`: how many stops, ended sessions and closed accesses `trust` may ask for in an hour.
4. `movement` asks its directory for `agent` and `learn_agents`; the answer exists in `agents`, the call is not made. `wallets.outlet_of` has no caller either (`registers/parts/unstarted.tsv`).

## Proposal

1. A movement type that returns a completed `instant_in` or other received payment, in whole or in part, linked to the original like a reversal. Never more than what was received less what has gone back (`MOV-044`), never below zero in the wallet. Two ways to begin it: a decision of two members of staff with reason, called by `transfers`; and without staff only where the country pack says `returned`. It carries the references of the network. One test for each: a part, a repeat, two at once, a crash between booking and sending, and an unknown outcome.
2. Give `Clearing` the currency of the institution and `Holdings` where the engine program makes one. `parts/books/tests/served/world.rs` shows how.
3. Refuse above the limit with an alert to the watch, as `risk` will do on my side.
4. Join the two calls where the engine program makes its directory.

## Not asked

The hold of the money, the decision of staff, the message to the customer and the answer to the network: `transfers` and `risk` do that.

## Until then

`transfers` keeps recalls of networks out. No country pack in use holds money back (`recalls.holdDays` 0), except the test country `XU`.

## Acceptance

The tests of point 1 in `modules/movement`, and the engine program builds and starts with the present `books`.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
| 2027-01-02 | W-CORE | Opened |
