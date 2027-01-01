# CR-0025 The guard and the watch know cash by a code and payments by a program

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-GUARD |
| Date | 2027-01-01 |
| State | open |
| Needed before | FWA-02 |

## Need

Two functions are built in `cards`, `payments` and `movement` and are off as delivered. Both need a rule of the guard.

1. **Cash by a code** (`CRD-080` to `CRD-086`). The person confirms the order itself: act `cash_out`, type `card_withdrawal`, class
   `person`, with the row `ends` (`instant`). The `approve` to the machine leaves through the exit `card` and needs a permit.
   Today the exit `card` rests on the statement `card` of a payment with a card, which does not exist here.
2. **Payments by a program** (`PMT-100` to `PMT-106`). The person confirms a mandate whose terms name a program key, the
   largest sum of one payment and of a period, the merchants, the end and the sum above which the person is asked. Each
   payment then carries the order that the program has signed (`kit_contract::program_order`).

## Proposal

1. A permit for `approve` of `CashRequested` with the confirmation of the order as its evidence. Checked: movement
   `authorised`, not past `ends`, amount equal to the confirmed amount, one permit for each movement.
2. The evidence of class `mandate` gets the program key and the signed order. Checked: signature, mandate not ended, merchant
   named, sum of one payment and of the period, order number used once, above the limit an approval of the person.
   The watch checks the same from the events.

The words of both contents stand in movement.md §14, proofs.md §2.1 and §13.2.

## Not asked

Payments by a program stay inside the institution, so no exit needs a new rule for them.

## Until then

`card.cashPartner` is empty and `payment.programsMax` is 0: nobody can begin either.

## Acceptance

Cases in the vectors of `wallet/proofs`: an order of cash at, after and above its terms and asked twice; an order of a
program within and above each bound, with a wrong key, repeated, and after the end of the mandate.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered
