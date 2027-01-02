# CR-0030 A container of shop payments for a person

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-ENGINE |
| Date | 2027-01-02 |
| State | open |
| Needed before | the step that builds baskets in `payments` (`PMT-090` to `PMT-096`) |

## Need

A customer pays all sellers of one basket with one confirmation; the total is reserved first, and each part is a movement of its own (`PMT-090` to `PMT-093`). The decision is W-0038 (`wallet/docs/adr/w-0038-one-payment-for-several-sellers.md`). The engine takes containers from `business` only.

## Proposal

1. `movement.SubmitContainer` and `GetContainer` also for `system` (`payments`), for the person of the session, with `approve` or `approve+` of that person over number, total and root.
2. 2 to 20 items, all `merchant_payment`, from one wallet of the person, in one currency. Anything else is refused before it is stored.
3. Limits and `risk.Decide` over the total, then one reserve of the total in the transaction that takes the container. An item draws from it. An item that ends without success frees its part once, also after a crash or a repeat. After the last item nothing is reserved.
4. An event for each item as for a single payment, without the container, so that `merchants` cannot tell a part from another payment (`PMT-095`).
5. Tests: property over random baskets and stops at every step (paid at most once, sum paid and freed = total), two hand-ins at once, one seller closed after the signature, a changed item, and a total above a limit whose parts are below it.

## Not asked

The agreement with the shop system, the names of the sellers, the page and the refund: `merchants` and `payments`.

## Until then

`payments` offers no basket; the function is off by default (W-0035).

## Acceptance

The tests of point 5, and a basket in the story `backend/tests/payment`.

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
