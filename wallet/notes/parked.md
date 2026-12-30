# Parked for the review phase

Nothing here is dropped: a branch is `READY` only when its list is empty or the lead has agreed to
what is left. One line for each attack or proof; who builds it takes the line out.

Taken out with F10, with the test that answers each: `modules/movement/tests/server/{parked,
parked_facts,arriving,receiving,claims,claim_faults,companies,company_attacks,governance}.rs` and
`modules/transfers/tests/server/{parked,recalls,abroad}.rs`.

## Transfers
- Events: same number with another ID, events out of order or altered, through the real outbox.
- A hostile answer of the vault or of the bank at each step of a request of the network.
- A stop between `RequestReturn` and its row; a recall that lapses before it was sent.
- A `movement` that gives a customer a `commission` or a second person in a quote is passed on
  unchecked; repeats of `PutNote`.

## Movement
- `reports`: the module's role can call `answer`, `resolve`, `note_report`, `accept_claim`; say
  what a taken-over module could do with each, and what stops it.
- Receive: the watch signal of MOV-034/a; the statement of the bank above the limits of watch
  section 4.3; settlement of `bank_transfer_in` (1200 to 1000).
- Receive: the approval rules of the receiver for money that comes in.
- A return before its original is completed, in another currency, and with two originals under
  one reference.
- The path rule of the database against trees of every size from 1 to some hundreds.
- A staff verdict at the same moment as the answer of the network.
- Hostile `Merchants`: a wallet of another kind, `2210` without an account or in another currency;
  a refund while `2210` is drained between the split and the booking.
- A refused or expired refund frees its part; many small refunds under `proportion`.
- A journal added to a reversal or refund after its commit by `ledger_write`: only the role of
  movement is proven refused.
- Payment and debit outside: the payee removed or renamed before sending.
- A recovery twice at once and below zero (once `debt_recovery` is built).

## Payments
- Automatic payment: a pause, an end or a block in the same moment as the run; a biller replaced in
  the catalogue; a closing of the party while a mandate is being confirmed.
- Hostile answers of `parties` and `wallets`, of the calendar (`notice_until`) and of the debit
  ports; hostile quotes and states of `movement`.

## All
- `make wallet-check` of the whole workspace on the final branch; time of the slowest suites.
