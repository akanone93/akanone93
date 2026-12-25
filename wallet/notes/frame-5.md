<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->
# Frame part 5: register of calls, key beside the pass, what a request hands on

State: parts 1 to 5 are built (register; key beside the pass; handed facts; `party.CheckRight`; purposes).

Proven: `t.sh -f` for kit-request, kit-program, kit-contract, api, service-part, staff-part, gateway-sim;
`make wallet-registers-check`, `cargo test -p crash --test register`. Not run: `make wallet-check`, module tests.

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

Next, outside the kit: `identity` reads `blocking_key`, `browser_key`, `staff_signatures` (so the block without a
session is still refused); identity and staff publish their signed lists (`Publisher`); somebody decides the rates
and writes the `purposes` file of each part (proofs §2.4). Two signatures of one person with two keys are seen only
by the owner of the keys. A scanned-code sign-in has no token and stays refused.
The module map does not let `risk` call `configuration` nor `operations` call `reporting`; `ClosureParticipant.*`
and `StaffQueue.*` belong to no module: all refused below a pass.

Traps: run `make wallet-registers` with `~/go/bin` in PATH. Docker must run for the tests. Migration 0010_lists is merged into 0008 (the number
belongs to the ledger). A purpose counts the entries of the top lists of an answer only; a new nested list needs its
own count. `people.address` unset: nobody acts for another.
