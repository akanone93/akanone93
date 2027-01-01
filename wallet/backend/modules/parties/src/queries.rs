// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "party", list = ALL;
    /// Stores a new party.
    write CreateParty = "queries/create_party.sql": (
        RowId, &'a str, Option<&'a str>, Option<&'a str>, Option<&'a str>, &'a [u8], &'a [u8],
        i32, Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>
    ) -> (Option<String>);
    /// Stores the names of a person.
    write AddNames = "queries/add_names.sql": (
        RowId, &'a [String], &'a [Option<Vec<u8>>], &'a [Option<Vec<u8>>],
        &'a [Option<Vec<u8>>], &'a [Option<Vec<u8>>], &'a [Option<Vec<u8>>],
        &'a [Option<Vec<u8>>], &'a [bool], &'a [Option<String>], &'a [Vec<u8>]
    ) -> (Option<String>);
    /// Stores the data of an organisation.
    write AddOrganisation = "queries/add_organisation.sql": (
        RowId, &'a [u8], Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>,
        Option<&'a str>, Option<&'a [u8]>, Option<&'a str>, bool, Option<&'a str>
    ) -> (Option<String>);
    /// Locks a party for a change.
    write LockParty = "queries/lock_party.sql":
        (RowId) -> (String, String, Option<Vec<u8>>, Option<Vec<u8>>);
    /// Changes the level.
    write SetLevel = "queries/set_level.sql": (RowId, &'a str) -> (String, String);
    /// Changes the state.
    write SetStatus = "queries/set_status.sql":
        (RowId, &'a str, Option<&'a str>, &'a str, &'a str) -> (String, String, String);
    /// Records the number of a register.
    write IdentityNumber = "queries/identity_number.sql":
        (RowId, &'a str, &'a [u8], &'a [u8], bool, Option<&'a str>, &'a str) -> (String);
    /// Records a contact.
    write AddContact = "queries/add_contact.sql": (
        RowId, RowId, &'a str, &'a [u8], Option<&'a [u8]>, Option<&'a str>, bool
    ) -> (String);
    /// Erases the personal data of a party.
    write Erase = "queries/erase.sql": (RowId) -> (String);
    /// Replaces wrapped keys.
    write Rewrap = "queries/rewrap.sql":
        (RowId, &'a [u8], &'a [u8], &'a [u8], &'a [u8], i32) -> (Option<String>);
    /// Notes or lifts a legal hold.
    write LegalHold = "queries/legal_hold.sql": (RowId, bool) -> (Option<String>);
    /// Which of these parties are erased.
    read ErasedAmong = "queries/erased_among.sql": (&'a [RowId]) -> (RowId);
    /// The state of a party.
    read StateOf = "queries/state_of.sql": (RowId) -> (String);
    /// Opens a claim of a number.
    write OpenClaim = "queries/open_claim.sql":
        (RowId, &'a [u8], &'a [u8], i64)
        -> (String, Option<RowId>, Option<String>, Option<String>);
    /// The holder answers a claim.
    write ConfirmClaim = "queries/confirm_claim.sql": (RowId, RowId, bool, i64) -> (String);
    /// Moves claims whose time or check has come.
    write AdvanceClaims = "queries/advance_claims.sql": (i64) -> (Option<String>);
    /// Ends contacts and changes of number that nobody has proven in time.
    write EndUnproven = "queries/end_unproven.sql": (i64) -> (RowId, String);
    /// Gives or keeps a claimed number.
    write DecideClaim = "queries/decide_claim.sql":
        (RowId, RowId, bool, RowId, &'a [u8], &'a str, &'a str) -> (String);
    /// The sealed number of a claim that waits for its decision.
    read ClaimValue = "queries/claim_value.sql": (RowId, RowId) -> (Vec<u8>);
    /// Begins the waiting time of a change of number.
    write RequestChange = "queries/request_change.sql":
        (RowId, RowId, &'a [u8], &'a [u8], i64) -> (String, Option<String>);
    /// Cancels a change of number.
    write CancelChange = "queries/cancel_change.sql": (RowId) -> (String);
    /// Ends the waiting time of a change.
    write CompleteChange = "queries/complete_change.sql": (RowId, RowId, &'a [u8]) -> (String);
    /// A change whose waiting time has passed.
    read DueChange = "queries/due_change.sql": () -> (RowId, RowId, Vec<u8>);
    /// Opens a case for each person who may be the same.
    write DetectDuplicates = "queries/detect_duplicates.sql": (RowId) -> (String);
    /// Ends or returns a duplicate case.
    write DecideDuplicate = "queries/decide_duplicate.sql":
        (RowId, RowId, bool, &'a str, &'a str) -> (String);
    /// Proposes a merge or finds it ready.
    write MergeStep = "queries/merge_step.sql": (RowId, RowId, &'a str) -> (String);
    /// Moves what belongs to the alias.
    write MergeExecute = "queries/merge_execute.sql": (
        RowId, RowId, &'a str, &'a str, &'a [RowId], &'a [RowId], &'a [Vec<u8>],
        &'a [String], &'a [Vec<u8>]
    ) -> (String);
    /// Records a death.
    write RecordDeath = "queries/record_death.sql":
        (RowId, &'a str, &'a [u8]) -> (String, String);
    /// Asks or confirms that a death was recorded in error.
    write CancelDeath = "queries/cancel_death.sql": (RowId, &'a str, &'a str) -> (String);
    /// Lifts the restriction that a new identity check ends.
    write IdentityChecked = "queries/identity_checked.sql": (RowId) -> (bool);
    /// The surviving party of an ID.
    read Survivor = "queries/survivor.sql": (RowId) -> (RowId);
    /// The contacts that a merge moves.
    read MovableContacts = "queries/movable_contacts.sql": (RowId) -> (RowId, Vec<u8>);
    /// The numbers of registers that a merge moves.
    read MovableNumbers = "queries/movable_numbers.sql": (RowId, RowId) -> (String, Vec<u8>);
    /// Records a reading of personal data.
    write LogReading = "queries/log_reading.sql":
        (&'a [RowId], &'a str, &'a str, Option<&'a str>, &'a str, &'a [String]) -> (Option<String>);
    /// Parties with a verified contact.
    read FindContact = "queries/find_contact.sql":
        (&'a [u8], &'a str, i64) -> (RowId, String, String, Option<Vec<u8>>);
    /// Parties with a number of a register.
    read FindNumber = "queries/find_number.sql":
        (&'a str, &'a [u8], i64) -> (RowId, String, String, Option<Vec<u8>>);
    /// Parties with all name parts and the date of birth.
    read Search = "queries/search.sql":
        (&'a [u8], &'a [Vec<u8>], i64, i64) -> (RowId, String, String, Option<Vec<u8>>);
    /// The names of persons.
    read Names = "queries/names.sql":
        (&'a [RowId]) -> (RowId, String, Option<Vec<u8>>, Option<Vec<u8>>);
    /// The columns of a party that a reading needs.
    read ReadParty = "queries/read_party.sql": (RowId) -> (
        String, String, String, Option<String>, Option<String>, bool, Option<String>,
        Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>
    );
    /// Every name of a party.
    read ReadNames = "queries/read_names.sql": (RowId) -> (
        String, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>,
        Option<Vec<u8>>, Option<Vec<u8>>, bool, Option<String>
    );
    /// The live contacts of a party, the verified and primary first.
    read ReadContacts = "queries/read_contacts.sql": (RowId) -> (
        RowId, String, Vec<u8>, String, Option<String>, Option<String>, bool
    );
    /// The numbers of registers of a party.
    read ReadNumbers = "queries/read_numbers.sql":
        (RowId) -> (String, Vec<u8>, bool, Option<String>);
    /// The data of an organisation.
    read ReadOrganisation = "queries/read_organisation.sql": (RowId) -> (
        Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, Option<String>, Option<Vec<u8>>,
        Option<String>, bool, Option<String>
    );
    /// Records a full view by staff unless the daily limit is reached.
    write Reveal = "queries/reveal.sql":
        (RowId, &'a str, &'a str, &'a str, &'a [String], &'a str, i64) -> (String);
    /// Keeps an alert of a refused reading.
    write RaiseAlert = "queries/raise_alert.sql":
        (&'a str, &'a str, &'a str) -> (Option<String>);
    /// Changes columns of a party.
    write UpdateParty = "queries/update_party.sql": (
        RowId, Option<i64>, Option<&'a str>, Option<&'a str>, Option<&'a [u8]>,
        Option<&'a [u8]>, Option<&'a str>, Option<&'a [u8]>, Option<&'a [u8]>,
        Option<&'a [u8]>, Option<&'a [u8]>, Option<bool>
    ) -> (Option<String>);
    /// Stores the name of one script.
    write PutName = "queries/put_name.sql": (
        RowId, &'a str, Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>,
        Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>, bool, Option<&'a str>
    ) -> (Option<String>);
    /// Replaces the hashes of the name parts.
    write SetNameParts = "queries/set_name_parts.sql":
        (RowId, &'a [Vec<u8>]) -> (Option<String>);
    /// Replaces the data of an organisation.
    write PutOrganisation = "queries/put_organisation.sql": (
        RowId, &'a [u8], Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>,
        Option<&'a str>, Option<&'a [u8]>, Option<&'a str>, bool, Option<&'a str>
    ) -> (Option<String>);
    /// Keeps the old values of changed fields.
    write AddHistory = "queries/add_history.sql":
        (RowId, &'a [String], &'a [Option<Vec<u8>>], &'a str, &'a str, Option<&'a [u8]>)
        -> (Option<String>);
    /// A page of the history, the newest first.
    read ReadHistory = "queries/read_history.sql": (RowId, Option<&'a str>, i64, i64) -> (
        i64, String, Option<Vec<u8>>, Option<String>, String, String, Option<Vec<u8>>
    );
    /// Stores a relation.
    write AddRelationRow = "queries/add_relation.sql": (
        RowId, &'a str, RowId, &'a str, &'a str, Option<RowId>, &'a [String], &'a str,
        Option<&'a str>, Option<&'a [u8]>, &'a str, Option<&'a [String]>
    ) -> (String);
    /// Changes the state of a relation.
    write MoveRelation = "queries/move_relation.sql":
        (RowId, &'a str, &'a str, Option<&'a str>) -> (String);
    /// One relation.
    read ReadRelation = "queries/read_relation.sql": (RowId) -> (
        RowId, String, String, String, String, String, String, Option<String>,
        Option<String>, bool, Option<String>, Option<i64>, String
    );
    /// Whether a proposal is older than its lifetime.
    read Lapsed = "queries/lapsed.sql": (RowId, i64, &'a str) -> (bool);
    /// The relations of a party or an outlet.
    read ListRelationRows = "queries/list_relations.sql": (&'a str, Option<&'a str>, RowId, i64)
        -> (
            RowId, String, String, String, String, String, String, Option<String>,
            Option<String>, bool, Option<String>, Option<i64>, String
        );
    /// The relation that gives a right now.
    read CheckRightRow = "queries/check_right.sql":
        (RowId, &'a str, &'a str, &'a str)
        -> (RowId, Option<String>, String, Option<String>, Option<i64>, String);
    /// Ends relations that lapsed or ran out.
    write EndDue = "queries/end_due.sql":
        (&'a str, i64) -> (RowId, String, String, String, String);
    /// Ends every relation of a party.
    write EndForParty = "queries/end_for_party.sql":
        (RowId, &'a str, bool) -> (RowId, String, String, String, String);
    /// The guardianships whose notice is due.
    write GuardianNotices = "queries/guardian_notices.sql":
        (&'a str, i32) -> (RowId, RowId);
    /// The start of the birthday on which a ward comes of age.
    read MajorityEnd = "queries/majority_end.sql": (&'a str, i32, &'a str) -> (String);
    /// Moves the end of the guardianships of a ward.
    write SetGuardianEnd = "queries/set_guardian_end.sql":
        (RowId, &'a str) -> (Option<String>);
    /// Keeps the report of a death by a nominee.
    write ReportByNominee = "queries/report_death_by_nominee.sql":
        (RowId, RowId, &'a [u8]) -> (String);
    /// Replaces the holdings of an organisation.
    write SetHoldings = "queries/set_holdings.sql": (
        RowId, &'a [RowId], &'a [String], &'a [i32], &'a [Vec<u8>], i32, i32
    ) -> (String);
    /// The beneficial owners of an organisation.
    read ReadOwners = "queries/read_owners.sql":
        (RowId, i32) -> (RowId, i32, String, String, String);
    /// Records order and share of a nominee.
    write PutNomineeRow = "queries/put_nominee.sql":
        (RowId, i32, i32, Option<&'a [u8]>) -> (String);
    /// Records an identity document.
    write AddDocumentRow = "queries/add_document.sql": (
        RowId, RowId, &'a str, &'a [u8], &'a [u8], &'a str, Option<&'a [u8]>,
        Option<&'a [u8]>, &'a str, Option<&'a str>, Option<&'a [u8]>, &'a str
    ) -> (String);
    /// The documents of a party that are not replaced.
    read ReadDocuments = "queries/read_documents.sql": (RowId) -> (
        RowId, String, Vec<u8>, String, Option<Vec<u8>>, Option<Vec<u8>>, String,
        Option<String>, Option<Vec<u8>>, String
    );
    /// The documents whose notice is due.
    write AdvanceDocuments = "queries/advance_documents.sql":
        (&'a str) -> (RowId, String, String);
    /// Keeps what `consent` says about matching contacts.
    write MatchingConsent = "queries/matching_consent.sql": (RowId, bool) -> (Option<String>);
    /// Counts the distinct numbers of the day.
    write CountMatches = "queries/count_matches.sql":
        (RowId, &'a str, &'a [Vec<u8>], i64) -> (String);
    /// Whether the consent is in force.
    read Consented = "queries/consented.sql": (RowId) -> (bool);
    /// The findable persons with these numbers.
    read MatchPhones = "queries/match_phones.sql":
        (&'a [Vec<u8>]) -> (Vec<u8>, RowId, Option<Vec<u8>>, Option<Vec<u8>>);
    /// Stores outside accounts.
    write PutAccounts = "queries/put_accounts.sql": (
        RowId, &'a str, &'a [RowId], &'a [String], &'a [Option<Vec<u8>>],
        &'a [Option<Vec<u8>>], &'a [String], &'a [Option<Vec<u8>>], &'a [Vec<u8>], &'a str
    ) -> (RowId);
    /// Stores private texts.
    write PutNotes = "queries/put_notes.sql": (
        RowId, &'a str, &'a str, &'a [RowId], &'a [String], &'a [Vec<u8>], &'a [String]
    ) -> (Option<String>);
    /// One outside account.
    read ReadAccount = "queries/read_account.sql": (RowId) -> (
        String, RowId, String, Option<Vec<u8>>, Option<Vec<u8>>, Option<String>,
        Option<String>, Option<Vec<u8>>, Option<Vec<u8>>
    );
    /// One private text.
    read ReadNote = "queries/read_note.sql":
        (RowId, &'a str) -> (String, RowId, String, Vec<u8>, Option<Vec<u8>>);
    /// Deletes what a module stored.
    write DeletePrivateRows = "queries/delete_private.sql":
        (&'a str, &'a [RowId], &'a [RowId]) -> (RowId);
    /// Deletes what has expired.
    write DropPrivate = "queries/drop_private.sql": (&'a str, &'a str) -> (Option<String>);
    /// The names of organisations.
    read OrganisationNames = "queries/organisation_names.sql": (&'a [RowId]) -> (RowId, Vec<u8>);
    /// Sets the mark that more care is needed; `false` when the party has none.
    write SetCare = "queries/set_care.sql":
        (RowId, &'a [u8], bool, Option<&'a [u8]>, &'a str, &'a str) -> (bool);
    /// Removes the mark.
    write EndCare = "queries/end_care.sql": (RowId) -> (bool);
    /// Deletes marks that ended.
    write DropCare = "queries/drop_care.sql": (&'a str) -> (i64);
    /// The mark in force.
    read ReadCare = "queries/read_care.sql":
        (RowId, &'a str) -> (Vec<u8>, bool, String, Option<Vec<u8>>);
    /// Parties whose keys are wrapped with an older key of the institution.
    read RewrapBatch = "queries/rewrap_batch.sql":
        (i32, i64) -> (RowId, Option<Vec<u8>>, Option<Vec<u8>>);
}
