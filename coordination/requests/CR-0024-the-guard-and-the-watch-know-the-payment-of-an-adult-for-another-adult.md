# CR-0024 The guard and the watch know the payment of an adult for another adult

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-GUARD |
| Date | 2027-01-01 |
| State | open |
| Needed before | FWA-02 |

## Need

An adult may pay for another adult (`PTY-120` to `PTY-127`). The word of the payer is then the payment confirmation of the
acting person together with the relation that the payer confirmed with `approve+`. The class `person` knows only the
approval of the paying person, so a permit for such a payment would be refused, and the watch would report it.

What `movement` writes now (movement.md §14, proofs.md §2.1): the content names the payer in `for` and the name of the
payer in the row `from`; the approval is that of the acting person; initiator and `movement.completed` name both.

## Proposal

1. The evidence of class `person` gets the payer's relation: relation ID, acting person, rights, largest sum of a
   month, named payees, end, and the approval of the payer over exactly these terms.
2. Guard and watch check: content `for` equals the payer; the relation is not over; the payee is named, or the right
   is `help.pay` and the payee is neither the acting person nor a party in which that person holds a role; the sum
   of the month.
3. `parties` hands the relation over when it begins and ends, as `movement` does with a mandate. W-CORE builds the
   sending side as soon as the form of the evidence stands in proofs.md.

## Not asked

Only transfers inside and payments to a merchant are open to a helper; nothing that leaves the institution. So the exit
needs no new rule now, only the watch.

## Until then

`party.helperMaxDays` stays 0: no customer can begin such a relation.

## Acceptance

A case in the vectors of `wallet/proofs`: a payment of a helper within and above the sum, to the helper, and after the
end of the relation.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered
