# Parked for the review phase

Nothing here is dropped: a branch is `READY` only when its list is empty or the lead has agreed to
what is left. One line for each attack or proof; who builds it takes the line out.

## Transfers
- The story with every real part, and what goes wrong between two modules: order
  `areas/orders/o-transfers-4.md`, complete, not begun.
- Events: same number with another ID, events out of order, a stop between the work and the note.
- Returned abroad: two reports at once; hostile `credit_return` (owner, currency, ID of another);
  a stop before the row; a job page that always fails.
- Network request: two answers at once; a hostile vault or bank answer at each step; instant off.
- Network recall: two requests at once; a stop between `RequestReturn` and its row; lapse before
  it was sent.

## Movement
- A stop between the end of a claim and the confirmation of the sender's counters: the job must
  put them right (`e803ec0b`).
- `reports`: the module's role can call `answer`, `resolve`, `note_report`, `accept_claim`; say
  what a taken-over module could do with each, and what stops it.

## Payments
- A story with every real part, as for transfers (needs `merchant_payment` and `network_debit`).
- A block and a debit claim at the same moment (`debitrun.rs`, `decide`).
- No name, number or shop text in errors and events of all parts.
- The attack list of `areas/orders/o-payments-2.md` line by line against `auto.rs`, `shops.rs`.
- The five debit operations in the suite of the interface (`tests/server/interface.rs`).
- `close_party` ends debit mandates too; split `interface.rs` and `stubs.rs` (over 500 lines).

## All
- `make wallet-check` of the whole workspace on the final branch; time of the slowest suites.
