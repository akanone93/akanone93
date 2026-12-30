<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Frame part 4 (W-0021, copies)
## State
Done: 1 pass for one operation; 2 `card.GetMasked` from `messages`; 3 copies from signed lists; 4 `settlement.EndPayoutAccount`.
Not done: 5 `ARC-088` (nothing built: `Purposes` is still not applied by a program; no document registers rates).
## Open after part 3 (refused)
- Owners publish no signed lists: form in `kit/request/src/lists.rs` (files `copies.folder/<owner>/<n>`, keys `keys/lists`). Not in any document yet.
- Staff hold no right: assignment signatures cannot be checked from `staff.GetLists` (`STF-020`, `STF-025`).
- Acting for another: `RightsSource` has no implementation in a program (`party.CheckRight`).
- Phone keys count on the signature of `identity` alone; the PIN proof of `PRF-005` is not checked by the parts.
## Traps
- `conventions.md` does not yet describe `session` of; `messages` does not yet subscribe to `payoutAccountChanged`.
- Not run: `make wallet-check`, tests of modules other than settlement, `cards` with the new table.
## Changes below a pass that are now refused (no approval of their own, no `of` words)
- `account`: ImportEntries, RebuildIndex
- `card`: Freeze
- `config`: PutTrial, Import
- `connector`: StoreCall, CallDirect, Enquire, CloseCall, PutTarget, TestTarget, RemoveTarget, ReceiveCallback, Deliver, StartConformance, ImportReport
- `consent`: Give, Withdraw, ReportUse, SubmitPart, ConfirmClosed
- `guard`: RequestPermit, RegisterKey, EndKey, ReportPinSet, ReportPhoneChange, RegisterMandate, EndMandate, RegisterCompanyRule, EndCompanyApprover, RegisterDestination, EndDestination, ApplyStaffKeys, ApplyReleases, PutCover, PutStop
- `identity`: RemoveDevice, EndSession, VerifyApproval, GetEvidence, RedeemPayerCode, StartUssdSession, VerifyUssdPin, BlockAccess, ExpectPerson
- `ledger`: OpenAccount, SetAccountStatus, CloseAccount, Post, PostAll, PlaceHold, CaptureHold, ReleaseHold, ExtendHold, RunProof
- `lending`: RunDayEnd
- `message`: Send
- `movement`: Quote, Submit, ApproveWithPin, Cancel, DecideApproval, SubmitContainer, EndMandate, ReportResult
- `party`: Create, Update, AddDocument, SetIdentityNumber, AddContact, ChangePhone, CancelPhoneChange, ClaimNumber, ConfirmNumber, AddRelation, AcceptRelation, EndRelation, SetOwnership, PutNominee, SetLevel, SetStatus, Erase, PutExternalAccount, PutNote, DeletePrivate
- `report`: RequestReport, CancelReport
- `risk`: Decide, SetProtection, RecordWarningAnswer, KeepAmount, ReleaseAmount, Screen, OpenCase, GetSuspicionReport
- `settlement`: PayOutNow, ImportStatement, StartReconciliation
- `staff`: PrepareChange
- `support`: OpenDispute
- `wallet`: Open, SetRestriction, LiftRestriction, Close, PutStatement, RunSafeguarding
