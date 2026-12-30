# Parked for the review phase

Nothing here is dropped: a branch is `READY` only when its list is empty or the lead has agreed to
what is left. One line for each attack or proof; who builds it takes the line out.

## Transfers
- What goes wrong between two modules: order `areas/orders/o-transfers-4.md`. The stories of a
  payment, a return and a schedule exist.
- Events: same number with another ID, events out of order, a stop between the work and the note.
- Returned abroad: two reports at once; hostile `credit_return` (owner, currency, ID of another);
  a stop before the row; a job page that always fails.
- Network request: two answers at once; a hostile vault or bank answer at each step; instant off.
- Network recall: two requests at once; a stop between `RequestReturn` and its row; lapse before
  it was sent.

- One network request reported at the same moment for two payers: one is stored, the other `known`.

## Movement
- A stop between the end of a claim and the confirmation of the sender's counters: the job must
  put them right (`e803ec0b`).
- `reports`: the module's role can call `answer`, `resolve`, `note_report`, `accept_claim`; say
  what a taken-over module could do with each, and what stops it.
- Receive: a statement of another account, institution or cell, unsigned, old, or used for two payments, against the real `Arrivals` with `wallet/proofs` (not built).
- Receive: one reference twice at once, same and other facts; zero, negative, huge amounts; a currency the wallet does not have.
- Receive: receiver closed or blocked between check and booking; a refusal of `wallet.Post` stays under the posting key after the block is lifted.
- Receive: program ends at each step (only the next report carries on; `resume` leaves money received alone).
- Receive: held money spent, withdrawn or released; plain SQL of the role calling `receive_payment`, `decide_incoming`, `step` with invented facts.
- Receive: the watch signal of MOV-034/a; the statement of the bank above the limits of watch §4.3; settlement of `bank_transfer_in` (1200 to 1000).

## Payments
- A story with every real part, as for transfers (needs `merchant_payment` and `network_debit`).
- Automatic payment: the program stops at each step of a run; a pause, end or block in the same moment as the run; a biller replaced in the catalogue.
- Split `interface.rs` and `stubs.rs` (over 500 lines); `auto.rs` of the tests is at the limit.

## All
- `make wallet-check` of the whole workspace on the final branch; time of the slowest suites.

## movement (W1-05): `return`
- Return without an original, above it, twice with one and two references, two side by side for one rest; program stopped after each step of `receive_payment` for a return.
- Return before its original is completed, in another currency, with two originals under one reference; blocked and screened source wallet; hostile `Arrivals` (original_ref on another type).
- A return decided `credit`, then blocked before booking: the sum row is given free again; a role call of `decide_incoming` that takes a counted return back.
## payments

- `People`: hostile answers of `parties` and `wallets` (other party, other wallet, other note kind).- Adapter to movement: hostile quote and state answers, a repeated key, a vault that answers for another person.
- A closing of the party while a debit mandate is being confirmed.
- Hostile answers of the calendar (`notice_until`) and of the debit ports.
- transfers: a `movement` that gives a customer a `commission` or a second person in a quote is passed on unchecked.

## movement
- network_debit: one debit twice with one reference (two quotes, both submitted, at once) or by another payee; direct SQL as the role for `guard_debit` and `mandate_payee`; payee removed or renamed before sending; the program ends at each step.
- unclaimed money paid to the owner and to the authority; the program ends at each step (with `dormancy_transfer`).
## movement (W1-05): containers and staff verdicts
- A recovery twice at once and below zero (once `debt_recovery` is built).
- An item changed, added or repeated after the confirmation: only one changed leaf and one
  changed, added and repeated submission are tried; amount, path and root column changed are not.
- The same container submitted twice at the same moment; two `take_item` of one item at once.
- The program ends within a container (needs execution of items).
- The path rule of the database against trees of every size from 1 to some hundreds.
- A staff verdict at the same moment as the answer of the network.
## movement (W1-05): `merchant_payment` and `refund`
- A refund for another merchant's payment, twice; many refunds of one payment side by side; the program stopped after each step of a payment and of a refund.
- A merchant suspended, or with a new account or wallet, between quote, submission and booking; the program stopped at each step.
- Hostile `Merchants`: another merchant in the answer, a wallet of another party or of another kind than merchant, `2210` without an account or in another currency.
- A refused or expired refund frees its part; role SQL: a refund movement without its sum, `put_shop` for an open payment; a refund of more than the unsettled money holds.

## movement (W1-05): the rules for all types
- A type or version switched off between quote and booking, at each path (second person, claim, mandate, service capture).
- A rule that lowers the level, unreadable, other currency, between quote and booking for a claim or a mandate.
- The pending notice sent twice by two jobs at the same moment.
- `movement.submitWait` ends during a sending to the network, a PIN approval or a mandate execution: nothing sent twice, the job carries each on.
- Restrictions and approval rules for money received, returns and claims taken by the receiver.
## movement (W1-05): reversals and refund split
- Reversal of a reversal, twice with two keys, side by side with a refund, after the money was spent; program stopped at each step; same key for another original.
- One staff twice as both signers (only the request layer and `reversal_two_staff` refuse); key reused with another reason.
- Refund: `2210` drained between the split and the booking; a payment in between; a merchant wallet blocked.
- transfers (tests/transfer): the whole story, hostile answers of `parties`, `wallets`, `movement` to the adapters, repeats of `PutNote`.
- transfers: movement events repeated, out of order, foreign or altered through the real outbox.
- transfers: request, split share, send-back and recall answered twice at the same moment; a stop between Completed and the event.
- movement/reversal: two parts at once; a part and a whole at once; a stop between the steps of a part.
- movement/reversal: the role posts a second journal under a reversal's ID after its commit; a
  part of a `merchant_payment` after `2210` was settled; proportion rounding on many small parts.

## movement, refunds with charges (order money-16)
- Two refunds at once, and a part beside the whole at once: one waits, the sum holds.
- A refund that fails between others under `full` or `proportion`: charges may stay with the institution, or a later reversal be refused by one minor unit.
- `quote_give_back` written for a quote before its movement exists (the role may insert it).
- A journal added to a reversal or refund after its commit by `ledger_write`: only the role of movement is proven refused.
- A hostile quote of a refund with wrong `fee_back` or `tax_back` through `put_shop`.
