// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "config", list = ALL;
    /// Opens a draft release.
    write NewRelease = "queries/new_release.sql": (RowId, &'a str, &'a str, &'a str) -> ();
    /// Returns a release to draft, if it may still change.
    write TouchRelease = "queries/touch_release.sql": (RowId, Option<i64>) -> (i64);
    /// Marks a draft as checked.
    write MarkChecked = "queries/mark_checked.sql": (RowId) -> (i64);
    /// Writes a version.
    write AddVersion = "queries/add_version.sql": (
        RowId, RowId, &'a str, &'a str, i32, &'a [u8], Option<RowId>, &'a str, &'a str
    ) -> ();
    /// One release.
    read Release = "queries/release.sql":
        (RowId) -> (
        String, String, String, i64, Option<i64>, Option<String>, Option<RowId>, Option<String>,
        Vec<String>
    );
    /// One version.
    read Version = "queries/version.sql": (RowId) -> (
        RowId, String, String, i64, i32, Vec<u8>, String, Option<RowId>, String, String, String, i64
    );
    /// The documents of a release.
    read Members = "queries/members.sql": (RowId) -> (String, String, i64, Vec<u8>, String, RowId);
    /// The documents of a release with the hashes of their content.
    read MemberHashes = "queries/member_hashes.sql": (RowId) -> (String, String, String);
    /// The number of the newest snapshot.
    read Newest = "queries/newest.sql": () -> (i64);
    /// The documents of a snapshot.
    read InForce = "queries/in_force.sql": (i64) -> (String, String, i64, Vec<u8>, String, RowId);
}
kit_db::queries! {
    module = "config", list = LIFE;
    /// The environment of this cell.
    read Cell = "queries/cell.sql": () -> (String);
    /// Active releases that name another cell.
    read Foreign = "queries/foreign.sql": () -> (i64);
    /// Records the result of a trial once.
    write AddTrial = "queries/add_trial.sql": (&'a str, &'a str, &'a str, &'a [u8]) -> ();
    /// When a result was recorded.
    read Trial = "queries/trial.sql": (&'a str, &'a str, &'a str) -> (String);
    /// The members of a release without a trial of their content.
    read Untried = "queries/untried.sql": (RowId) -> (String, String);
    /// The rule sets of a release without a silent run of their content.
    read Unsilent = "queries/unsilent.sql": (RowId) -> (String);
    /// Gives up a release that is not active.
    write Withdrawal = "queries/withdraw.sql": (RowId, i64) -> (i64);
    /// One page of versions.
    read VersionPage = "queries/list_versions.sql":
        (Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<RowId>, i64) -> (
            RowId, RowId, String, String, i64, i32, Vec<u8>, String, Option<RowId>, String, String,
            String, i64
        );
    /// The releases of that page.
    read ReleasePage = "queries/list_releases.sql":
        (Option<&'a str>, Option<&'a str>, Option<&'a str>, Option<RowId>, i64) -> (
            RowId, String, String, String, i64, Option<i64>, Option<String>, Option<RowId>,
            Option<String>, Vec<String>
        );
}
kit_db::queries! {
    module = "config", list = ACTIVATION;
    /// Holds the schedule until the transaction ends.
    read Hold = "queries/hold.sql": () -> (i64);
    /// Schedules, activates or returns a release.
    write Advance = "queries/advance.sql": (RowId, Option<i64>, &'a str, Option<&'a str>) -> (Option<i64>);
    /// The releases whose time is reached.
    read Due = "queries/due.sql": () -> (RowId);
    /// Of each member: whether another version is scheduled, and whether its base is outdated.
    read Stale = "queries/stale.sql": (RowId) -> (String, String, bool, bool);
}
kit_db::queries! {
    module = "config", list = SIGNING;
    /// The releases of a range of snapshot numbers, in their order.
    read ChainIds = "queries/chain_ids.sql": (i64, i64) -> (RowId);
    /// The stored facts of releases.
    read Sealed = "queries/sealed.sql": (&'a [RowId]) -> (
        RowId, Option<i64>, String, String, Option<String>, Option<RowId>, Option<String>,
        Option<String>, String
    );
    /// The documents of releases.
    read SealedMembers = "queries/sealed_members.sql":
        (&'a [RowId]) -> (RowId, String, String, i64, Vec<u8>, String, RowId, i32);
    /// The signatures of the open changes of releases.
    read Signatures = "queries/signatures.sql":
        (&'a [RowId]) -> (RowId, String, String, Vec<u8>, String);
    /// Releases with a change that may still end or be signed.
    read OpenChanges = "queries/open_changes.sql": () -> (RowId, RowId, String);
    /// Opens a change for a checked release.
    write Submission = "queries/submit.sql": (RowId, i64, RowId, &'a str, &'a str) -> (Option<i64>);
    /// Keeps one signature.
    write Approve = "queries/approve.sql":
        (RowId, RowId, &'a str, &'a str, &'a [u8], &'a str) -> (i64);
}
kit_db::queries! {
    module = "config", list = SWITCH;
    /// Every switch with the content that its clearing signs.
    read SwitchStates = "queries/switch_state.sql":
        () -> (String, bool, i64, Option<String>, Option<String>);
    /// The signatures of the present number of each switch.
    read SwitchSignatures = "queries/switch_signatures.sql":
        () -> (String, String, String, Vec<u8>, String);
    /// Every emergency switch, with a change that waits.
    read Switches = "queries/switches.sql":
        () -> (String, bool, String, String, String, Option<RowId>);
    /// One switch.
    read SwitchOne = "queries/switch_one.sql": (&'a str) -> (bool, i64, String, String, String);
    /// Stops a feature under the next number.
    write Switch = "queries/switch.sql": (&'a str, &'a str, &'a str) -> (String);
    /// Notes the change that would clear a stop.
    write SwitchAsk = "queries/switch_ask.sql":
        (&'a str, i64, RowId, &'a str, &'a str, &'a str, &'a str) -> (i64);
    /// The clearings that wait for signatures.
    read SwitchOpen = "queries/switch_open.sql": () -> (String, i64, RowId, String, String);
    /// Keeps one signature of a clearing.
    write SwitchSign = "queries/switch_sign.sql":
        (&'a str, i64, RowId, &'a str, &'a str, &'a [u8], &'a str) -> (i64);
    /// Clears a stop that has its signatures.
    write SwitchClear = "queries/switch_clear.sql": (&'a str, i64, RowId) -> (i64);
    /// Ends a change that gave no signatures.
    write SwitchDrop = "queries/switch_drop.sql": (&'a str, i64, RowId) -> (i64);
    /// Holds one key until the transaction ends.
    read SwitchLock = "queries/switch_lock.sql": (&'a str) -> (i64);
    /// The first answer of a key.
    read SwitchAnswer = "queries/switch_answer.sql": (&'a str) -> (String, String);
    /// Keeps the first answer of a key.
    write SwitchKeep = "queries/switch_keep.sql": (&'a str, &'a str, &'a str) -> ();
}
kit_db::queries! {
    module = "config", list = ATTEST;
    /// Active releases that nothing states to be active.
    read Unattested = "queries/unattested.sql": () -> (RowId);
    /// Notes the change that states it.
    write AttestAsk = "queries/attest_ask.sql": (RowId, RowId) -> ();
    /// The statements that wait for signatures.
    read AttestOpen = "queries/attest_open.sql": () -> (RowId, RowId);
    /// Keeps one signature of a statement.
    write AttestSign = "queries/attest_sign.sql":
        (RowId, RowId, &'a str, &'a str, &'a [u8], &'a str) -> (i64);
    /// Ends a change that gave no signatures.
    write AttestDrop = "queries/attest_drop.sql": (RowId, RowId) -> ();
    /// The signatures of a statement.
    read Attestation = "queries/attestation.sql": (RowId) -> (String, String, Vec<u8>, String);
}
kit_db::queries! {
    module = "config", list = TRANSFER;
    /// Where a release came from.
    read Origin = "queries/origin.sql": (RowId) -> (Option<String>, Option<String>, bool);
    /// The release that a key has made.
    read Intent = "queries/intent.sql": (&'a str) -> (RowId, String);
    /// Records once where a new draft came from.
    write SetOrigin = "queries/set_origin.sql":
        (RowId, &'a str, &'a str, Option<&'a str>, Option<&'a str>, bool) -> (i64);
    /// The trial results of the documents of a release.
    read Trials = "queries/trials.sql": (RowId) -> (String, String, Vec<u8>);
}
kit_db::queries! {
    module = "config", list = INSTITUTION;
    /// Writes the institution once.
    write NewInstitution = "queries/new_institution.sql":
        (RowId, &'a str, &'a str, &'a str, &'a str) -> ();
    /// Whether the cell has a release, in force or not.
    read Begun = "queries/begun.sql": () -> (RowId);
    /// The institution of the cell.
    read Institution = "queries/institution.sql":
        () -> (RowId, String, String, String, String, String, Vec<String>, i64);
    /// Moves the institution to another state.
    write Move = "queries/move.sql":
        (i64, &'a str, &'a str, Option<&'a str>, &'a str, Option<&'a str>) -> (i64);
    /// The notices that are not ended.
    read Notices = "queries/notices.sql":
        () -> (String, Vec<String>, String, String, Vec<String>, String);
    /// One notice by its ID or the key of its request.
    read Notice = "queries/notice.sql":
        (&'a str, &'a str) -> (String, Vec<String>, String, String, Vec<String>, String);
    /// Writes a notice.
    write Announce = "queries/announce.sql": (
        &'a str, &'a [String], &'a str, &'a str, &'a [String], &'a str, &'a str, &'a str, &'a str
    ) -> ();
    /// Ends or withdraws a notice.
    write EndNotice = "queries/end_notice.sql": (&'a str, &'a str, &'a str, &'a str) -> (String);
    /// Takes the alert of a day; nothing if it was given already.
    write Alert = "queries/alert.sql": (&'a str, &'a str) -> (String);
}
