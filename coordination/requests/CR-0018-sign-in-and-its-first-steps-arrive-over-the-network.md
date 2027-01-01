# CR-0018 Sign-in and its first steps arrive over the network

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | the whole cell with one command (RUN-01) |

## Need

The programs `api`, `business` and `portal` now hand calls on (`FWA-12`), but the program of `identity` refuses every
step before a session exists. `kit-request` takes a pass without a token for two operations only (`identity.BlockAccess`,
and from a browser `identity.CompleteSignIn`), and a call from an edge without a pass only for the two sign-in steps of the
staff. So `identity.StartSignIn`, `AddProof`, `SendCode`, `GetChallenge`, `SetPin` and `CompleteSignIn` from the app are
refused, and nobody can sign in over the network (identity §4.2, `PLT-070`).

## Proposal

Say for each operation of `identity` whose document names `public` what may come with it: nothing, or a pass that only
the phone or browser key signs. Then let `Checker::without_token` and the admission of `kit-program` take exactly this
list, generated from the declarations and not written by hand. `identity` checks the signature against the key that the
sign-in began with. It is a rule of sessions, so the list goes to the maintainer first.

## Not asked

No change in the edge: `api` forwards such a pass already, and `business` forwards what the declaration opens to `public`.

## Until then

Every sign-in over the network is refused. Tests go on with sessions that they make themselves.

## Acceptance

A sealed `identity.StartSignIn` through the program `api` reaches `identity`, and the whole sign-in ends with a token
that `api` accepts for the next call.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
| 2027-01-01 | W-CORE | Written |
