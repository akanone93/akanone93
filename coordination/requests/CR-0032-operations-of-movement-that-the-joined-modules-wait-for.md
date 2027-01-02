# CR-0032 Operations of movement that the joined modules wait for

| | |
|---|---|
| From | W-CORE, feat/ready-wallet-core |
| To | W-ENGINE |
| Date | 2027-01-02 |
| State | open |
| Needed before | RUN-02 |

## Need

The modules around the engine are joined. What still keeps payments from running from start to end are operations of `movement` that no interface offers yet. Each group below is one slice; A and B open the most. All of them follow the rules in force: whole minor units, one answer for one key, a refusal where something is unknown, no question over the network inside a transaction, and a caller that is named in the rights of the operation.

Requirements: `TRF-083`, `TRF-086`, `TRF-113`, `TRS-033`, `SUP-068`, and the payment parts of cards, lending, savings, business and settlement.

## Proposal

New operations in `wallet/proto/wallet/v1/movement.proto`, additive; the caller in brackets is the only one.

**A. What a movement was**
1. `GetMovementFacts(movement_id)` [savings, lending, merchants, agents, settlement, support; each only for a movement with a side of its own]: type, state, amount, currency, both wallets, outlet, quote ID, reference and order reference, the movement it relates to, the sending institution. The alternative is that `movement.completed` names the wallets and the quote ID.
2. `GetByKey(key)` [the module that gave the key]: the state of its own submission, so that "not sent" and "not known" differ.
3. `ListInFlight(network, after)` [settlement], in pages.

**B. What a module submits**
1. `BookCardPayment(key, kind, card_id, party_id, wallet_id, amount, cash, hold_id)` [cards]: authorisation, clearing, reversal and refund; an amount above the hold is a new check, never a silent one.
2. Payout, collection and a batch of collections of a loan [lending].
3. Interest with tax [savings]: today its quote port refuses it.
4. Price, submit and cancel a container, and the state of each line (file, row, state, movement) [business].
5. Hold, release and book a return of a debit [business].

**C. Received money** [transfers]
1. `HoldReceived(movement_id, hold_id, amount)` answers party and amount held: at least 0, at most the amount, never above what is still there less the other holds; the same hold gives the same answer.
2. `ReleaseReceived(movement_id, hold_id)` ends that hold alone.
3. `ReturnReceived(movement_id, hold_id, amount, key)` sends back to the source out of that hold alone, once for a key.
4. Whether the receiving party is the asking staff member: yes, no or unknown.

**D. What the engine asks before it takes money**
1. `trust`: `trusted_rule` and `first_payment_rule`, with payee and warnings, when a payment begins to wait; `trust` already keeps them and offers `ConfirmPayment` and `DeclinePayment`.
2. `savings`: whether a goal or a group allows the payment. `merchants`: whether a sale is still open. `transfers`: who may claim. `agents`: whether the quote of the outlet stands.
W-CORE builds the answering operation of each as soon as this request names the fields.

Tests for each: another caller refused, the same key twice, the same key with other content, two at once, a stop between the steps, an amount of one unit too much.

## Not asked

Nothing in the modules around the engine, and no change of permits, caps or confirmations. Card types, debits and claims stay switched off until both sides are tested.

## Until then

Each place answers "not done" and is asked again; nothing is taken as paid. The list stands in `wallet/registers/parts/unanswered.tsv`.

## Acceptance

The rows of the group leave `unanswered.tsv`, and a test on the running programs takes one payment of each kind from quote to completion and back.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
| 2027-01-02 | W-CORE | Written |
