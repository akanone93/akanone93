<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Note: identity stops (order people-11)

## State
- The ten `KNOWN` findings of `tests/flows/kill.rs` are closed; the list is removed.
- Acts that end their key in their own transaction (`Intention::ends_with`): GetChallenge,
  GetCodeOwner, PrepareApproval, ChangePin. SendCode derives its code from the request, so a
  repeat sends the same one.
- Found and corrected: ChangePhone used up the code in one transaction and noted the change
  in another; a stop between them lost the code and the change.
- Comparison only: UnblockAccess and SetConfirmer never run late (nothing done is right);
  SwitchRole and StartUssdSession count no token that was not handed out.
- `tests/flows/kill_more.rs` stops bank sign-in, USSD approval, recovery job, completion,
  VerifyApproval, RedeemPayerCode and ChangePhone.

## Open
- `UNRUN` keeps ten names: five ask for what is not built or stays refused (old phone,
  sessions of a company, envelope number, evidence for the permit, payment approval); the
  other five are stopped in `kill_more.rs`, except AnswerApproval with only a session.
- No stop test of AnswerApproval that allows a new phone; the job `EndPhone` and the second
  recovery job alone are not stopped.
- A held PrepareApproval does not end its key: a stop may leave a second approval in review.
- A bank sign-in stopped after the call to the bank needs a new sign-in.

## Proven
`t.sh -f identity`, `cargo test -p crash --test register`.
