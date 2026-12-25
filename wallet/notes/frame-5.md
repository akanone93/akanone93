<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->
# Frame part 5: register of calls, key beside the pass, what a request hands on

State: part 1 is built. Parts 2 to 5 are not built (call limit of the order).

Proven: `t.sh -f kit-contract` and `-f kit-request`, `t.sh kit-program`. `registers/calls/*.tsv` gives
`kit/contract/src/calls.rs`; `belongs` takes a change below a pass only by a line, by `session` of, or for the
operation of the pass. `make wallet-registers-check` and `cargo test -p crash --test register` passed.

From the list of frame-4, in the register: card.Freeze; consent.Give, Withdraw; guard.RegisterKey, RegisterMandate,
EndMandate, RegisterDestination, EndDestination; identity.RemoveDevice, EndSession, BlockAccess; ledger.OpenAccount,
CloseAccount, Post, PlaceHold, ReleaseHold, RunProof; movement.Quote, Submit, Cancel, EndMandate; party.Create,
Update, ChangePhone, AddRelation, SetLevel, SetStatus, PutExternalAccount; risk.SetProtection, RecordWarningAnswer,
KeepAmount, ReleaseAmount, Screen, OpenCase; settlement.PayOutNow, ImportStatement; staff.PrepareChange;
support.OpenDispute; wallet.Open, SetRestriction, LiftRestriction, Close. Refused below a pass: account.ImportEntries,
RebuildIndex; config.PutTrial, Import; connector.StoreCall, CallDirect, Enquire, CloseCall, PutTarget, TestTarget,
RemoveTarget, ReceiveCallback, Deliver, StartConformance, ImportReport; consent.ReportUse, SubmitPart, ConfirmClosed;
guard.RequestPermit, EndKey, ReportPinSet, ReportPhoneChange, RegisterCompanyRule, EndCompanyApprover, ApplyStaffKeys,
ApplyReleases, PutCover, PutStop; identity.VerifyApproval, GetEvidence, RedeemPayerCode, StartUssdSession,
VerifyUssdPin, ExpectPerson; ledger.SetAccountStatus, PostAll, CaptureHold, ExtendHold; lending.RunDayEnd;
message.Send; movement.ApproveWithPin, DecideApproval, SubmitContainer, ReportResult; party.AddDocument,
SetIdentityNumber, AddContact, CancelPhoneChange, ClaimNumber, ConfirmNumber, AcceptRelation, EndRelation,
SetOwnership, PutNominee, Erase, PutNote, DeletePrivate; report.RequestReport, CancelReport; risk.Decide,
GetSuspicionReport; settlement.StartReconciliation; wallet.PutStatement, RunSafeguarding. What a module does by its
own steps (connector calls, messages, screening, jobs, movement's booking) goes by its purpose, not by a person's
pass.

Findings for the owners:
- The module map does not let `risk` call `configuration`: `risk.TrialRules` cannot reach   `config.PutTrial`.
  `operations` cannot call `reporting`: report.* from a queue stays refused.
- `ClosureParticipant.*` and `StaffQueue.*` belong to no module: refused below a pass.
- A module cannot act below a staff pass at all (`on_behalf` wants a signed-in person), so the   lines of `operations`
  count only when that is handed on.

Next: part 2 (key beside the pass: `Registers::key` in kit/request, `wallet-pass` in program/admission.rs, parts/api
pass envelope, kit_copy_keys of 0008/0010; the next kit migration needs a free number below 10), then 3, 4
(`Persons.rights` has no source), 5 (`Purposes` is applied by no program).

Traps: run `make wallet-registers` with `~/go/bin` in PATH. Docker must run for the tests.
