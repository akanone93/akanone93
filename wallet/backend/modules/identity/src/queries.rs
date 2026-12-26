// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module. Locks are taken in the order access, device, session, codes,
//! recovery, confirmer.

use kit_db::{At, RowId};

kit_db::queries! {
    module = "identity", list = ALL;
    /// The access of a person, shared until the change is done.
    lock(1) LockAccess = "queries/lock_access.sql": (&'a [RowId]) -> (String);
    /// A phone, without a lock.
    read FindDevice = "queries/find_device.sql": (RowId) -> (RowId, String);
    /// A phone, shared until the change is done.
    lock(2) LockDevice = "queries/lock_device.sql": (&'a [RowId]) -> (RowId, String);
    /// A sign-in or session.
    read FindSession = "queries/find_session.sql":
        (RowId) -> (String, Option<RowId>, Option<RowId>, String, Option<Vec<u8>>, At, bool);
    /// A sign-in or session, locked for its change.
    lock(3) LockSession = "queries/lock_session.sql": (&'a [RowId]) -> (String, bool);
    /// Opens a sign-in.
    write AddSession = "queries/add_session.sql":
        (RowId, Option<RowId>, Option<RowId>, &'a str, Option<&'a [u8]>, i32) -> (At);
    /// Makes the running sign-in the session, once.
    write ActivateSession = "queries/activate_session.sql":
        (RowId, &'a str, &'a str, &'a [u8], i32) -> (At, At, At);
    /// The keys of a phone that count.
    read UsableKeys = "queries/usable_keys.sql": (RowId) -> (String, Vec<u8>, String);
    /// The keys of a phone that its enrolment names.
    read EnrolmentKeys = "queries/enrolment_keys.sql": (RowId) -> (String, Vec<u8>, String);
    /// Whether a key of this phone has ended.
    read EndedKey = "queries/ended_key.sql": (&'a str, RowId) -> (String);
    /// Ends the approval key of a phone.
    write EndApprovalKey = "queries/end_approval_key.sql": (RowId) -> ();
    /// Adds a new approval key.
    write AddApprovalKey = "queries/add_approval_key.sql":
        (&'a str, &'a [u8], RowId, RowId, &'a [u8]) -> (String);
    /// A phone as a person sees it.
    read DeviceView = "queries/device_view.sql": (RowId) -> (
        RowId, RowId, Option<String>, Option<String>, Option<String>, String, Option<String>,
        Option<i16>, Vec<String>, Option<String>, At, Option<At>, Option<At>, Option<At>, bool, bool
    );
    /// The phones of a person that are not removed, newest first.
    read ListDevices = "queries/list_devices.sql": (RowId, Option<RowId>, i64) -> (
        RowId, RowId, Option<String>, Option<String>, Option<String>, String, Option<String>,
        Option<i16>, Vec<String>, Option<String>, At, Option<At>, Option<At>, Option<At>, bool, bool
    );
    /// Every key that a phone ever had.
    read PhoneKeys = "queries/phone_keys.sql": (RowId) -> (String, String);
    /// Names the physical phone, within the limit of persons.
    write BindPhone = "queries/bind_phone.sql": (RowId, &'a str, i32) -> (bool,);
    /// Approvals and their evidence.
    write AddApproval = "queries/add_approval.sql": (RowId, &'a str, &'a str, &'a str, RowId, &'a str,
        Option<&'a str>, &'a [u8], Option<RowId>, At, i32) -> (RowId);
    /// AddState, see its statement.
    write AddState = "queries/add_state.sql": (RowId, &'a str) -> ();
    /// FindApproval, see its statement.
    read FindApproval = "queries/find_approval.sql": (&'a str) -> (RowId, String, String, RowId, String, Option<String>, Vec<u8>, Option<RowId>, At, bool, String);
    /// ApprovalById, see its statement.
    read ApprovalById = "queries/approval_by_id.sql": (RowId) -> (RowId, String, String, RowId, String, Option<String>, Vec<u8>, Option<RowId>, At, bool, String);
    /// AddEvidence, see its statement.
    write AddEvidence = "queries/add_evidence.sql": (RowId, &'a str, &'a str, Option<RowId>, Vec<String>, &'a str,
        &'a [u8], &'a [u8], &'a [u8]) -> ();
    /// UsedBy, see its statement.
    read UsedBy = "queries/used_by.sql": (RowId) -> (String, String, Vec<String>, String, Vec<u8>);
    /// AddProofOf, see its statement.
    write AddProofOf = "queries/add_proof_of.sql": (RowId, RowId, &'a [u8]) -> ();
    /// ProofsOf, see its statement.
    read ProofsOf = "queries/proofs_of.sql": (RowId) -> (RowId, Vec<u8>);
    /// AddQuestion, see its statement.
    write AddQuestion = "queries/add_question.sql": (RowId, Option<RowId>, &'a str,
        Option<&'a str>, Option<&'a str>) -> ();
    write UseRelease = "queries/use_release.sql": (RowId, &'a str, &'a [u8]) -> (RowId,);
    read HeldRefused = "queries/held_refused.sql": (RowId, &'a str, &'a [u8]) -> (bool,);
    write AddHeld = "queries/add_held.sql": (RowId, RowId, &'a str, &'a [u8], i32) -> (RowId,);
    read FindHeld = "queries/find_held.sql": (RowId) -> (RowId, bool);
    write DecideHeld = "queries/decide_held.sql": (RowId, RowId, RowId, bool, &'a [u8], i32)
        -> (RowId,);
    write EndReview = "queries/end_review.sql": (RowId, &'a str) -> ();
    /// FindQuestion, see its statement.
    read FindQuestion = "queries/find_question.sql": (RowId) -> (Option<RowId>,);
    /// ListQuestions, see its statement.
    read ListQuestions = "queries/list_questions.sql": (RowId, RowId, RowId, i64) -> (RowId, String, String, String,
        String, String, At, At, bool,
        Option<String>, Option<String>);
    /// AddRefused, see its statement.
    write AddRefused = "queries/add_refused.sql": (RowId, &'a str, &'a str, &'a [u8]) -> ();
    /// OpenEvidence, see its statement.
    read OpenEvidence = "queries/open_evidence.sql": (RowId, RowId) -> (RowId, Vec<u8>);
    /// AddReading, see its statement.
    write AddReading = "queries/add_reading.sql": (RowId, RowId) -> ();
    /// CloseEvidence, see its statement.
    write CloseEvidence = "queries/close_evidence.sql": (RowId) -> ();
    /// SignerPhone, see its statement.
    read SignerPhone = "queries/signer_phone.sql": (&'a str, RowId) -> (RowId, bool, bool, bool);
    /// TrustedPhones, see its statement.
    read TrustedPhones = "queries/trusted_phones.sql": (RowId) -> (RowId,);
    /// Counts an attempt in the present hour.
    write CountAttempt = "queries/count_attempt.sql": (&'a str, &'a [u8]) -> (i32);
    write AddPair = "queries/add_pair.sql": (&'a [u8], &'a [u8]) -> (At);
    write CountToken = "queries/count_token.sql": (At, i32) -> (i32);
    write TokenRateTold = "queries/token_rate_told.sql": (At) -> (bool);
    write SetAssurance = "queries/set_assurance.sql": (RowId, i16, i16) -> ();
    read AnyLimited = "queries/any_limited.sql": (&'a [RowId]) -> (bool,);
    take ForgetRates = "queries/forget_rates.sql": () -> (At);
    take ForgetAttempts = "queries/forget_attempts.sql": () -> (String);
    take ForgetPairs = "queries/forget_pairs.sql": () -> (At);
    /// Voids the open code of a sign-in.
    write VoidCode = "queries/void_code.sql": (RowId, &'a str) -> ();
    /// The code of this hash, also a used or voided one, and whether it still counts.
    read SameCode = "queries/same_code.sql": (RowId, &'a str, &'a [u8]) -> (At, bool);
    /// Stores the hash of a new code.
    write AddCode = "queries/add_code.sql":
        (RowId, &'a str, &'a [u8], &'a [u8], i16, i32) -> (At);
    /// The open code of a sign-in, locked for one try.
    lock(4) LockCode = "queries/lock_code.sql": (&'a [RowId]) -> (RowId, String, Vec<u8>, bool);
    /// Counts one try of a code and ends it if it was right.
    write TryCode = "queries/try_code.sql": (RowId, bool) -> ();
    /// Stores a proof, once.
    write AddProof = "queries/add_proof.sql": (&'a [u8], RowId, &'a str) -> (String);
    /// The proofs that passed.
    read PassedProofs = "queries/passed_proofs.sql": (RowId) -> (String, At);
    /// Stores a used confirmation, once.
    write UseConfirmation = "queries/use_confirmation.sql": (&'a [u8], RowId) -> (RowId);
    /// A session as its own requests are checked against it.
    read OwnSession = "queries/own_session.sql":
        (RowId, i32) -> (Option<RowId>, Option<RowId>, Option<String>, String, Option<String>,
            Option<String>, String, Option<String>, bool, bool);
    /// Opens the session of the new role after the one before has ended.
    write AddSwitched = "queries/add_switched.sql":
        (RowId, RowId, &'a str, Option<&'a str>) -> (At);
    /// Ends the sessions that use a right, of one person or of all.
    write EndActing = "queries/end_acting.sql": (&'a str, Option<RowId>, &'a str) -> ();
    /// Counts and notes a change of the number.
    write NotePhoneChange = "queries/note_phone_change.sql":
        (RowId, RowId, &'a [u8], i32, bool) -> (String,);
    /// The open code for a new number, locked for one try.
    lock(4) LockPhoneCode = "queries/lock_phone_code.sql": (&'a [RowId]) -> (RowId, Vec<u8>, Vec<u8>, bool);
    /// Notes the change of a PIN as a security event.
    write NotePinChange = "queries/note_pin_change.sql": (RowId) -> ();
    /// Whether this phone was trusted during the running cooling-off.
    read FreshPhone = "queries/fresh_phone.sql": (RowId) -> (bool,);
    /// Whether the cooling-off runs, and until when.
    read RaisingNow = "queries/raising_now.sql": (RowId) -> (bool, Option<At>);
    /// The sessions of a person that still count.
    read LiveSessions = "queries/live_sessions.sql": (RowId) -> (RowId,);
    /// Ends sessions.
    write EndSessions = "queries/end_sessions.sql": (&'a [RowId], &'a str) -> ();
    /// Locks the screen of a session.
    write LockScreen = "queries/lock_screen.sql": (RowId) -> ();
    /// Ends the lock of a screen.
    write UnlockScreen = "queries/unlock_screen.sql": (RowId) -> ();
    /// Counts the next token of a session.
    write NoteToken = "queries/note_token.sql": (RowId) -> ();
    /// One session.
    read ViewSession = "queries/view_session.sql": (RowId) -> (RowId, Option<RowId>, String, String, String, Option<String>, Option<String>,
        Option<String>, At, Option<At>, Option<At>, At, Option<At>, String, Option<String>);
    /// The sessions of a person, newest first.
    read ListedSessions = "queries/list_sessions.sql":
        (RowId, Option<&'a str>, Option<RowId>, i64) -> (RowId, Option<RowId>, String, String, String, Option<String>, Option<String>,
        Option<String>, At, Option<At>, Option<At>, At, Option<At>, String, Option<String>);
    /// What happened to a person, newest first.
    read ListedSignals = "queries/list_signals.sql":
        (RowId, Option<RowId>, Option<At>, i64) -> (
        RowId, String, At, Option<RowId>, Option<RowId>, Option<String>, Option<String>, Option<RowId>
    );
    /// The access of a person with whether a phone can confirm.
    read SecurityState = "queries/security_state.sql":
        (RowId) -> (String, Option<At>, Option<String>, Option<At>, Option<At>, Option<At>, bool);
    /// Agents who may confirm persons, with their numbers.
    read ListedConfirmers = "queries/list_confirmers.sql":
        (Option<&'a str>, Option<RowId>, i64) -> (RowId, RowId, String, At, Option<At>, i64, i64, i64);
    /// The access of a person, held by this change alone.
    lock(1) LockAccessAlone = "queries/lock_access_alone.sql": (&'a [RowId]) -> (String);
    /// A phone, held by this change alone.
    lock(2) LockDeviceAlone = "queries/lock_device_alone.sql": (&'a [RowId]) -> (RowId, String);
    /// Keeps the phone of a sign-in until its end.
    write AddPending = "queries/add_pending.sql": (RowId, RowId, &'a [u8], &'a [u8],
        Option<&'a [u8]>, &'a str, &'a str, &'a str, &'a str) -> (RowId);
    /// The phone of a sign-in.
    read FindPending = "queries/find_pending.sql": (RowId) -> (RowId, Vec<u8>, Vec<u8>,
        Option<Vec<u8>>, String, String, String, String, Option<Vec<u8>>);
    /// Stores the statement of the face check, once.
    write SetFaceProof = "queries/set_face_proof.sql": (RowId, &'a [u8]) -> ();
    /// Deletes the waiting phone of a finished sign-in.
    write DropPending = "queries/drop_pending.sql": (RowId) -> ();
    /// Adds a phone.
    write AddDevice = "queries/add_device.sql": (RowId, RowId, &'a str, &'a str, &'a str) -> ();
    /// Adds a key that was never known.
    write AddKey = "queries/add_key.sql": (&'a str, &'a [u8], &'a str, RowId, RowId,
        Option<&'a [u8]>, &'a [u8]) -> (String);
    /// Makes a registered phone trusted.
    write TrustDevice = "queries/trust_device.sql": (RowId, Vec<String>) -> ();
    /// Names person and phone of a sign-in.
    write BindSession = "queries/bind_session.sql": (RowId, RowId, RowId) -> ();
    /// The phones of a person that count towards the limit.
    read CountedPhones = "queries/counted_phones.sql": (RowId) -> (RowId,);
    /// Whether the person ever had a trusted phone.
    read HadPhone = "queries/had_phone.sql": (RowId) -> (bool,);
    /// Removes a phone for good.
    write RemovePhone = "queries/remove_device.sql": (RowId, &'a str) -> ();
    /// Starts or extends the cooling-off.
    write StartCoolingOff = "queries/start_cooling_off.sql": (RowId, i32) -> ();
    /// Notes the answer of the guard about the keys of a phone.
    write SetPhoneGuardState = "queries/set_phone_guard_state.sql": (RowId, &'a str) -> ();
    /// The access of a person as it stands.
    read FindAccess = "queries/find_access.sql":
        (RowId) -> (String, Option<String>, Option<String>, Option<At>, Option<At>);
    /// Blocks an open access.
    write CloseAccess = "queries/close_access.sql": (RowId, &'a str, &'a str) -> ();
    /// Leaves an access only for reading until a date.
    write ReadOnlyAccess = "queries/read_only_access.sql": (RowId, &'a str, At) -> ();
    /// Opens a blocked access again.
    write OpenAccess = "queries/unblock_access.sql": (RowId, &'a str) -> ();
    /// Trusts blocked phones of a person again.
    write UnblockPhones = "queries/unblock_phones.sql": (RowId, Vec<RowId>) -> ();
    /// Writes a signal that no change of a row writes.
    write AddSignal = "queries/add_signal.sql":
        (&'a str, RowId, Option<RowId>, Option<RowId>, Option<&'a str>) -> ();
    /// The signals of this transaction, for their events.
    write TakeSignals = "queries/take_signals.sql": () -> (
        String, RowId, Option<RowId>, Option<RowId>, Option<String>, bool, Option<String>,
        Option<String>, Option<String>, Option<String>, Option<String>, Option<String>,
        Option<String>, Option<String>, Option<At>
    );
    /// Who a session belongs to.
    read SessionOwner = "queries/session_owner.sql": (RowId) -> (Option<RowId>,);
    /// The position from which a later reading misses nothing.
    read EndPosition = "queries/end_position.sql": () -> (String,);
    /// What ended in the last 10 min.
    read EndedRecent = "queries/ended_recent.sql": () -> (String, Option<RowId>, Option<String>, At, String);
    /// What ended since a position.
    read EndedSince = "queries/ended_since.sql": (&'a str) -> (String, Option<RowId>, Option<String>, At, String);
    /// The newest payer code of a person.
    read LatestPayerCode = "queries/latest_payer_code.sql": (RowId) -> (RowId,);
    /// The person of a scanned code.
    read PayerByScan = "queries/payer_by_scan.sql": (&'a [u8]) -> (RowId,);
    /// A payer code, locked for its use.
    lock(5) LockPayerCode = "queries/lock_payer_code.sql": (&'a [RowId]) -> (
        RowId, String, Option<String>, i64, Option<String>, Vec<u8>, Vec<u8>, String, bool,
        Option<String>, Option<String>, Option<String>, Option<RowId>, Option<i64>);
    /// What a payer code was made with.
    read MadePayerCode = "queries/made_payer_code.sql": (RowId) -> (
        RowId, String, Option<String>, i64, Option<String>, Vec<u8>, i16, At);
    /// Ends the active code of a person.
    write EndPayerCodes = "queries/end_payer_codes.sql": (RowId) -> ();
    /// Stores the hashes of a new code.
    write AddPayerCode = "queries/add_payer_code.sql": (RowId, RowId, &'a str, Option<&'a str>,
        i64, Option<&'a str>, &'a [u8], &'a [u8], i16, &'a [u8], &'a [u8], i16, i32) -> (At);
    /// Counts one wrong try of the active code.
    write TryPayerCode = "queries/try_payer_code.sql": (RowId) -> ();
    /// Uses a code, once.
    write RedeemCode = "queries/redeem_payer_code.sql":
        (RowId, &'a str, &'a str, &'a str, Option<RowId>, Option<i64>) -> ();
    /// Opens a recovery.
    write AddRecovery = "queries/add_recovery.sql":
        (RowId, &'a str, Option<RowId>, Option<&'a [u8]>, Option<RowId>, i32) -> (At);
    /// A recovery as it stands.
    read FindRecovery = "queries/find_recovery.sql": (RowId) -> (
        String, String, Option<String>, Option<RowId>, Option<RowId>, bool, At, Option<At>, bool,
        Option<RowId>, bool, Option<Vec<u8>>, Option<Vec<u8>>);
    /// The recovery of a sign-in.
    read RecoveryOfSession = "queries/recovery_of_session.sql": (RowId) -> (RowId,);
    /// The open recovery of a person.
    read OpenRecoveryOf = "queries/open_recovery_of.sql": (RowId) -> (RowId, String);
    /// The sets of a recovery and what each misses; the database holds them.
    read RecoverySets = "queries/recovery_sets.sql": (RowId) -> (i32, Vec<String>, Vec<String>);
    /// The proofs of a recovery.
    read RecoveryGiven = "queries/recovery_given.sql": (RowId) -> (String, At);
    /// A recovery, held by this change alone.
    lock(6) LockRecovery = "queries/lock_recovery.sql": (&'a [RowId]) -> (String);
    /// Names the person of a recovery, once.
    write BindRecovery = "queries/bind_recovery.sql": (RowId, RowId) -> ();
    /// Ends the recoveries of a person whose time is over.
    write ExpireRecoveries = "queries/expire_recoveries.sql": (RowId) -> ();
    /// Starts the waiting time.
    write StartWaiting = "queries/start_waiting.sql": (RowId, i32, At) -> (At);
    /// Moves an open recovery on or ends it.
    write MoveRecovery = "queries/move_recovery.sql": (RowId, &'a str, Option<&'a str>) -> ();
    /// The recoveries that this transaction has ended, for their events.
    write TakeEndedRecoveries = "queries/take_ended_recoveries.sql":
        () -> (RowId, Option<RowId>, String, String, Option<String>);
    /// Marks that the completion runs.
    write MarkCompleting = "queries/mark_completing.sql": (RowId, &'a [u8]) -> ();
    /// Takes the mark back after the PIN service has refused.
    write UnmarkCompleting = "queries/unmark_completing.sql": (RowId) -> ();
    /// Ends a recovery with success.
    write CompleteRecovery = "queries/complete_recovery.sql": (RowId, RowId) -> ();
    /// Forgets the new number after it was handed over.
    write ForgetNewPhone = "queries/forget_new_phone.sql": (RowId) -> ();
    /// Stores the hashes of the code that the person shows.
    write AddPersonCode = "queries/add_person_code.sql": (RowId, &'a [u8], &'a [u8], i32) -> (At);
    /// The recovery of a shown code.
    read PersonCodeOf = "queries/person_code_of.sql": (&'a [u8], &'a [u8]) -> (RowId, bool);
    /// Records that a member of staff has seen the name behind a code.
    write AddCodeView = "queries/add_code_view.sql": (RowId, RowId, RowId, &'a str) -> ();
    /// Uses a shown code, once.
    write UsePersonCode = "queries/use_person_code.sql": (RowId) -> (RowId,);
    /// Notes who saw the person.
    write AddConfirmation = "queries/add_confirmation.sql": (RowId, &'a str, RowId, Option<RowId>,
        Option<RowId>, &'a str, Option<&'a [u8]>, i32) -> (At);
    /// The confirmation that somebody has given.
    read ConfirmationOf = "queries/confirmation_of.sql": (RowId, RowId) -> (String, At);
    /// Who has confirmed a recovery.
    read RecoveryConfirmers = "queries/recovery_confirmers.sql": (RowId) -> (RowId, Option<RowId>);
    /// The evidence of the agent.
    read ConfirmationEvidence = "queries/confirmation_evidence.sql":
        (RowId, &'a str) -> (Option<Vec<u8>>,);
    /// The signatures of the two who allowed a recovery in review.
    read ReviewEvidence = "queries/review_evidence.sql": (RowId) -> (Vec<u8>,);
    /// The person of a trusted phone with this key.
    read PhoneKeyOwner = "queries/phone_key_owner.sql": (&'a str) -> (RowId,);
    /// Whether this agent has confirmed this person before.
    read ConfirmedBefore = "queries/confirmed_before.sql": (RowId, RowId) -> (RowId,);
    /// A confirmer, held by this change alone.
    lock(7) LockConfirmer = "queries/lock_confirmer.sql": (&'a [RowId]) -> (String, RowId);
    /// Confirmations of one agent in a day.
    read ConfirmationsToday = "queries/confirmations_today.sql": (RowId) -> (i64,);
    /// Stores a decision of two members of staff.
    write AddReview = "queries/add_review.sql": (RowId, RowId, RowId, bool, &'a [u8]) -> ();
    /// Enters an agent who may confirm persons.
    write SetConfirmerRow = "queries/set_confirmer.sql": (RowId, RowId, RowId, RowId) -> ();
    /// Ends an agent who may confirm persons.
    write EndConfirmer = "queries/end_confirmer.sql": (RowId, RowId, RowId, RowId) -> ();
    /// A confirmer with its counts.
    read ViewConfirmer = "queries/view_confirmer.sql":
        (RowId) -> (RowId, String, At, Option<At>, i64, i64, i64);
    /// Notes the guardian of a child.
    write AddGuardian = "queries/add_guardian.sql": (RowId, RowId) -> ();
    /// The guardian of a child.
    read GuardianOf = "queries/guardian_of.sql": (RowId) -> (RowId,);
    /// Notes for which child and phone a guardian is asked.
    write AddGuardianQuestion = "queries/add_guardian_question.sql": (RowId, RowId, &'a str) -> ();
    /// The latest question to a guardian for a phone of a child.
    read GuardianAsked = "queries/guardian_asked.sql":
        (RowId, RowId, &'a str) -> (RowId, Option<String>, bool, String);
    /// Cancels the approvals of a person that still wait.
    write CancelOpenApprovals = "queries/cancel_open_approvals.sql": (RowId) -> ();
    /// Removes every phone of a person but this one.
    write RemoveOtherPhones = "queries/remove_other_phones.sql": (RowId, RowId) -> ();
    /// The keys of the phone of a completed recovery that the guard has not yet taken.
    read EnrolmentWaiting = "queries/enrolment_waiting.sql": (RowId) -> (RowId, Vec<u8>);
    /// Starts the cooling-off of a completed recovery.
    write StartRecoveryCooling = "queries/start_recovery_cooling.sql": (RowId, i32) -> ();
    /// A one-time number for a passkey.
    write AddChallenge = "queries/add_challenge.sql": (&'a [u8], RowId, i32) -> (At);
    /// Uses a one-time number of this session, once.
    write TakeChallenge = "queries/take_challenge.sql": (&'a [u8], RowId) -> (bool,);
    /// Adds a passkey.
    write AddPasskeyRow = "queries/add_passkey.sql":
        (&'a str, RowId, &'a [u8], &'a str, &'a [u8], i64, RowId) -> (String,);
    /// The passkey that an approval has added.
    read PasskeyOfApproval = "queries/passkey_of_approval.sql": (RowId) -> (String, RowId);
    /// Whether this person has this passkey.
    read PasskeyState = "queries/passkey_state.sql": (&'a str, RowId) -> (String,);
    /// Ends a passkey.
    write EndPasskey = "queries/remove_passkey.sql": (&'a str, RowId) -> ();
    /// The passkeys of a person.
    read ListPasskeys = "queries/list_passkeys.sql": (RowId) -> (String, Vec<u8>, RowId);
    /// Opens the sign-in of a browser.
    write AddWebSession = "queries/add_web_session.sql": (RowId, i32) -> (At);
    /// Keeps the key and the code of a browser.
    write AddWeb = "queries/add_web.sql": (RowId, &'a [u8], &'a str, &'a [u8], i32) -> (At);
    /// The sign-in that shows this code and was not scanned.
    read WebByCode = "queries/web_by_code.sql": (&'a [u8]) -> (RowId, At);
    /// Gives a code to one phone, once.
    write ScanWeb = "queries/scan_web.sql": (RowId, RowId, RowId, RowId, i16) -> (bool,);
    /// The browser that asked with this approval.
    read WebByApproval = "queries/web_by_approval.sql":
        (RowId) -> (RowId, RowId, RowId, i16);
    /// The sign-in of a browser.
    read WebBySession = "queries/web_by_session.sql":
        (RowId) -> (String, Option<RowId>, Option<RowId>, Option<i16>, Option<Vec<u8>>);
    /// Keeps the yes of the phone, once.
    write AllowWeb = "queries/allow_web.sql": (RowId, &'a [u8]) -> ();
    /// A passkey that counts.
    read FindPasskey = "queries/find_passkey.sql": (&'a str) -> (RowId, Vec<u8>, i64);
    /// Takes the next counter of a passkey.
    write UsePasskey = "queries/use_passkey.sql": (&'a str, RowId, i64) -> (bool,);
    /// Makes the sign-in of a browser the session, once.
    write ActivateWeb = "queries/activate_web.sql":
        (RowId, RowId, &'a str, &'a str, &'a [u8], i32) -> (At, At, At);
    /// Opens a session on USSD; nothing for a session of the operator that was used.
    write AddUssdSession = "queries/add_ussd_session.sql": (RowId, RowId, &'a str, i32) -> (At);
    /// The sessions on USSD of a person that run.
    read UssdSessions = "queries/ussd_sessions.sql": (RowId) -> (RowId,);
    /// Opens the private pages of a session on USSD, once.
    write OpenUssdPages = "queries/open_ussd_pages.sql": (RowId, &'a [u8]) -> (bool,);
    /// What `risk` is told about phone and person.
    read RiskFacts = "queries/risk_facts.sql":
        (RowId, Option<RowId>) -> (Option<i16>, Option<At>, Option<String>);
    /// The proof with which a challenged sign-in began.
    read FindRiskChallenge = "queries/find_risk_challenge.sql": (RowId) -> (String);
    /// Notes that a sign-in needs a second proof.
    write AddRiskChallenge = "queries/add_risk_challenge.sql": (RowId, &'a str) -> ();
    /// Sends a running recovery to the two members of staff.
    write HoldRecovery = "queries/hold_recovery.sql": (RowId) -> ();
    /// A signal that is noted once for its cause.
    write AddNoted = "queries/add_noted.sql": (&'a str, RowId, Option<RowId>, Option<RowId>,
        Option<&'a str>, Option<RowId>, Option<&'a [u8]>) -> ();
    /// The lock of a PIN, once.
    write AddPinLocked = "queries/add_pin_locked.sql": (RowId, Option<RowId>, Option<RowId>) -> ();
    /// Takes the key of a change, or says what stands under it.
    write ClaimRequest = "queries/claim_request.sql":
        (&'a [u8], &'a str, RowId, &'a [u8], bool) -> (String, i32, Option<Vec<u8>>);
    /// Ends the run that holds a key: its answer is kept, or the key is free again.
    write EndRequest = "queries/end_request.sql":
        (&'a [u8], &'a str, RowId, i32, &'a str, Option<&'a [u8]>) -> ();
    /// Ends the running key inside the transaction of its act.
    write EndRunning = "queries/end_running.sql":
        (&'a [u8], &'a str, RowId, &'a [u8], Option<&'a [u8]>) -> ();
    /// The state of a key.
    read RequestState = "queries/request_state.sql": (&'a [u8], &'a str, RowId) -> (String,);
    /// Forgets keys that are older than 7 days.
    take ForgetRequests = "queries/forget_requests.sql": () -> (RowId);
    /// Enters a key that signs tokens.
    write AddTokenKey = "queries/add_token_key.sql": (&'a str, &'a [u8]) -> ();
    /// Whether the key of this name is this one.
    read SameTokenKey = "queries/same_token_key.sql": (&'a str, &'a [u8]) -> (bool);
    /// Ends a key that signs tokens, after a break-in or not.
    write EndTokenKey = "queries/end_token_key.sql": (&'a str, bool) -> ();
    /// The keys that sign tokens.
    read TokenKeys = "queries/token_keys.sql": () -> (String, Vec<u8>, bool);
    read ReadyKeys = "queries/ready_keys.sql": (i32) -> (i64);
    /// Marks the keys that a published list has held.
    write KeysListed = "queries/keys_listed.sql": (&'a str) -> ();
    /// The name of the key that signs a token now.
    read SigningKey = "queries/signing_key.sql": (i32, RowId) -> (String);
    /// The time of the next list, which never goes back.
    write RaiseListTime = "queries/raise_list_time.sql": () -> ();
    /// The state of the lists, locked for one publication.
    write LockListState = "queries/lock_list_state.sql":
        () -> (bool, At, Option<At>, String, String, i64);
    /// What has ended since the position.
    read ListEnds = "queries/list_ends.sql":
        (&'a str) -> (String, Option<RowId>, Option<String>, String);
    /// Persons whose access is open again after an end.
    read PersonsBack = "queries/persons_back.sql": () -> (RowId);
    /// What the last published list has told.
    write ListTold = "queries/list_told.sql": (At, &'a str, i64) -> ();
    /// Keeps one signed list under the number of the state.
    write AddSignedList = "queries/add_signed_list.sql": (i64, &'a [u8]) -> ();
    /// The kept lists from a number on.
    read SignedLists = "queries/signed_lists_from.sql": (i64) -> (Vec<u8>);
    /// Removes the lists that no part needs any more.
    write DropOldLists = "queries/drop_old_lists.sql": () -> ();
    /// Notes a person who is expected.
    write AddExpected = "queries/add_expected.sql": (RowId) -> ();
    /// Whether the person is expected, as a child with a guardian always is.
    read IsExpected = "queries/is_expected.sql": (RowId) -> (bool,);
    /// The first PIN that a sign-in has begun.
    read FindFirstPin = "queries/find_first_pin.sql": (RowId) -> (Vec<u8>, Option<At>);
    /// The access of a person who has none yet.
    write AddAccess = "queries/add_access.sql": (RowId) -> ();
    /// Marks a first PIN before the PIN service is asked.
    write MarkFirstPin = "queries/mark_first_pin.sql": (RowId, RowId, &'a [u8]) -> (RowId,);
    /// Takes the mark of a first PIN back, which the PIN service has refused.
    write DropFirstPin = "queries/drop_first_pin.sql": (RowId) -> ();
    /// Ends a first PIN.
    write FinishFirstPin = "queries/finish_first_pin.sql": (RowId, At) -> (RowId,);
    /// Opens a sign-in in a browser at the bank.
    write AddExternalSession = "queries/add_external_session.sql": (RowId, i32) -> (At);
    /// What the sign-in at the bank has to be answered with.
    write AddExternal = "queries/add_external.sql": (RowId, &'a [u8], &'a [u8], &'a str) -> ();
    /// A sign-in at the bank.
    read FindExternal = "queries/find_external.sql":
        (RowId) -> (Vec<u8>, Vec<u8>, String, Option<RowId>, Option<Vec<u8>>);
    /// Uses a code of the bank, once, and one for each sign-in.
    write TakeExternalCode = "queries/take_external_code.sql": (&'a [u8], RowId) -> (RowId,);
    /// The person who is linked to this subject of the bank.
    read LinkedPerson = "queries/linked_person.sql": (&'a str, &'a [u8]) -> (RowId,);
    /// Notes whom the bank has named.
    write NameExternal = "queries/name_external.sql":
        (RowId, RowId, &'a [u8], &'a [u8]) -> (RowId,);
    /// The session on USSD that this person has dialled and that runs.
    read UssdLine = "queries/ussd_line.sql": (RowId) -> (Option<String>,);
}

/// A recovery as it is stored.
pub(crate) type RecoveryRow = (
    String,
    String,
    Option<String>,
    Option<RowId>,
    Option<RowId>,
    bool,
    At,
    Option<At>,
    bool,
    Option<RowId>,
    bool,
    Option<Vec<u8>>,
    Option<Vec<u8>>,
);

/// An approval as it stands.
pub(crate) type ApprovalRow = (
    RowId,
    String,
    String,
    RowId,
    String,
    Option<String>,
    Vec<u8>,
    Option<RowId>,
    At,
    bool,
    String,
);

/// A question with its approval.
pub(crate) type QuestionRow = (
    RowId,
    String,
    String,
    String,
    String,
    String,
    At,
    At,
    bool,
    Option<String>,
    Option<String>,
);

/// A session as a person sees it.
pub(crate) type SessionRow = (
    RowId,
    Option<RowId>,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    At,
    Option<At>,
    Option<At>,
    At,
    Option<At>,
    String,
    Option<String>,
);

/// One entry of the list of ends.
pub(crate) type EndedRow = (String, Option<RowId>, Option<String>, At, String);

/// A phone as it is stored, with when it was last used and what its keys can do.
pub(crate) type DeviceRow = (
    RowId,
    RowId,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
    Option<i16>,
    Vec<String>,
    Option<String>,
    At,
    Option<At>,
    Option<At>,
    Option<At>,
    bool,
    bool,
);

/// A signal with what its event tells.
pub(crate) type SignalRow = (
    String,
    RowId,
    Option<RowId>,
    Option<RowId>,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<At>,
);
