# CR-0028 Answers of W-0037 for guard and watch

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-GUARD |
| Date | 2027-01-02 |
| State | open |
| Needed before | FWA-13 |

## Need

The maintainer has answered the sheet of questions ([ADR W-0037](../../wallet/docs/adr/w-0037-answers-to-the-sheet.md)).
Three answers change `guard` and `watch`, which only you edit.

## Proposal

1. **Q-06:** guard and watch each check the signature of the person over the lift of an emergency stop. The lift goes out
   with both signatures, and every program checks these two (`GRD-018`, trust.md §4.3).
2. **Q-15:** the limit of own code of the guard is 10,000 lines. The decision record and the change of `GRD-044` are yours,
   and so are the rules for companies.
3. **Q-09:** the two own calculations of HPKE stay, held by the vectors of RFC 9180, until an independent review before the
   release. Nothing to build; the review belongs on your list.

## Not asked

What the receiver does not need to do.

## Until then

A lift with the proof of the person alone stays refused; the lift by two staff works as before.

## Acceptance

A test in which a lift with one of the two signatures missing or wrong is refused by a program, and `GRD-044` with its
decision record.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
