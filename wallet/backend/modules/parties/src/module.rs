// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module, its settings and why it does not do something.

use core::future::{Future, ready};
use core::pin::Pin;
use core::time::Duration;
use std::sync::Arc;

use kit_contract::{Code, Token};
use kit_db::{DbError, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, PartyId, Random};

use crate::keys::KeyService;
use crate::seal::Sealer;
use crate::{PartyError, PartyEvent, PartyNameScript};

/// The settings of parties.md §9 that the built operations use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `party.dataKeyCache`, at most 5 minutes.
    pub data_key_cache: Duration,
    /// `party.keyTimeout`.
    pub key_timeout: Duration,
    /// `party.searchMaxResults`, 1 to 100.
    pub search_max_results: u8,
    /// `identity.coolingOff`: the waiting time of a change of number.
    pub cooling_off: Duration,
    /// `party.contactProofLifetime`: how long a contact or a change of number waits for a proof.
    pub contact_proof_lifetime: Duration,
    /// `party.claimHolderPeriod`.
    pub claim_holder_period: Duration,
    /// `party.claimCheckLifetime`.
    pub claim_check_lifetime: Duration,
    /// `party.staffRevealDailyMax`: parties whose full values one person of staff may read a day.
    pub staff_reveal_daily_max: u32,
    /// The time zone of the institution, which decides where a day begins.
    pub time_zone: Arc<str>,
    /// The ID that stands in the history for a change that no person made.
    pub institution: Arc<str>,
    /// `names.paymentScript` of the country pack.
    pub payment_script: Option<PartyNameScript>,
    /// `party.ownerThreshold` in parts per million.
    pub owner_threshold: i32,
    /// `party.majorityAge`.
    pub majority_age: u8,
    /// `party.majorityNoticeDays`.
    pub majority_notice_days: u16,
    /// `party.relationProposalLifetime`.
    pub relation_proposal_lifetime: Duration,
    /// `party.helperMaxDays`: how long an adult may act for another at most; 0 offers it not.
    pub helper_max_days: u16,
    /// `party.findableDefault`: whether phone contacts may find a new person (`PTY-051`).
    pub findable_default: bool,
    /// `party.documentReminderDays`.
    pub document_reminder_days: u16,
    /// `party.documentGrace`.
    pub document_grace_days: u16,
    /// `party.contactMatchRequestMax`.
    pub contact_match_request_max: u16,
    /// `party.contactMatchDailyMax`.
    pub contact_match_daily_max: u32,
    /// `party.textMaxLength`.
    pub text_max_length: u16,
    /// `party.careNeeds`: what can help a person; a code never names a cause.
    pub care_needs: Vec<Code>,
    /// `party.careContacts`.
    pub care_contacts: Vec<Code>,
    /// `party.careMaxDays`.
    pub care_max_days: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            data_key_cache: Duration::from_secs(300),
            key_timeout: Duration::from_secs(2),
            search_max_results: 20,
            cooling_off: Duration::from_hours(24),
            claim_holder_period: Duration::from_hours(14 * 24),
            claim_check_lifetime: Duration::from_hours(30 * 24),
            contact_proof_lifetime: Duration::from_hours(24),
            staff_reveal_daily_max: 200,
            time_zone: "Etc/UTC".into(),
            institution: "ins_01jv000000e00800000000000a".into(),
            payment_script: None,
            owner_threshold: 250_000,
            majority_age: 18,
            majority_notice_days: 30,
            relation_proposal_lifetime: Duration::from_hours(30 * 24),
            helper_max_days: 0,
            findable_default: false,
            document_reminder_days: 30,
            document_grace_days: 30,
            contact_match_request_max: 500,
            contact_match_daily_max: 2_000,
            text_max_length: 2_000,
            // Without the lists of the institution no mark is taken.
            care_needs: Vec::new(),
            care_contacts: Vec::new(),
            care_max_days: 365,
        }
    }
}

/// Why parties did not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// Parties refuse, with a code of their own.
    #[error("{0}")]
    Refused(#[from] PartyError),
    /// The request is refused with a general code.
    #[error("{0}")]
    General(GeneralError),
    /// The database did not do the work.
    #[error("the database did not do the work")]
    Database(#[from] DbError),
    /// A stored value does not have the form that this program writes.
    #[error("the stored value {0} does not have its form")]
    Damaged(&'static str),
}

impl Fault {
    /// `WLT-1301` for the named field.
    pub(crate) fn field(name: &'static str) -> Self {
        match kit_contract::Code::parse(name) {
            Ok(field) => Self::Refused(PartyError::FieldInvalid { field }),
            Err(_) => Self::Damaged("field name"),
        }
    }
}

/// Writes an event of the module into the transaction of its change.
pub trait Outbox: Send + Sync {
    /// Stores the event about the entity.
    fn write<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        subject: String,
        event: PartyEvent,
    ) -> Work<'t, (), DbError>;
}

/// Whether a proof shows that a person possesses a number. The module cannot tell by itself.
pub trait PhoneProofs: Send + Sync {
    /// Whether the proof is good for this party and this number.
    fn proves<'a>(
        &'a self,
        party: PartyId,
        number: &'a str,
        proof: &'a Token,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>>;
}

/// Without a way to check proofs, none is good.
struct NoProofs;

impl PhoneProofs for NoProofs {
    fn proves<'a>(
        &'a self,
        _: PartyId,
        _: &'a str,
        _: &'a Token,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(ready(false))
    }
}

/// The parties. It keeps nothing in memory but opened keys for a short time.
#[derive(Clone)]
pub struct Parties {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) sealer: Arc<Sealer>,
    pub(crate) settings: Settings,
    outbox: Arc<dyn Outbox>,
    pub(crate) proofs: Arc<dyn PhoneProofs>,
    pub(crate) boundaries: Boundaries,
}

pub(crate) const fn row(party: PartyId) -> RowId {
    RowId::new(party.to_bytes())
}

pub(crate) fn party_of(row: RowId) -> Result<PartyId, Fault> {
    PartyId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("party id"))
}

impl Parties {
    /// Parties whose keys come from this service and whose look-ups use this key of the
    /// institution, which is separate from every encryption key.
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        keys: Arc<dyn KeyService>,
        lookup: &[u8; 32],
        settings: Settings,
        outbox: Arc<dyn Outbox>,
    ) -> Self {
        let sealer = Arc::new(Sealer::new(
            keys,
            lookup,
            clock.clone(),
            settings.data_key_cache,
            settings.key_timeout,
        ));
        Self {
            clock,
            random,
            sealer,
            settings,
            outbox,
            proofs: Arc::new(NoProofs),
            boundaries: Boundaries::default(),
        }
    }

    /// Parties that accept the proofs of a number that this check accepts.
    #[must_use]
    pub fn with_proofs(mut self, proofs: Arc<dyn PhoneProofs>) -> Self {
        self.proofs = proofs;
        self
    }

    /// Has the step boundaries told to this watch, as the tests that stop the program do.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }

    /// Drops the opened keys of a party. Every replica calls it on `party.erased`.
    pub fn forget_keys(&self, party: PartyId) {
        self.sealer.forget(party);
    }

    pub(crate) async fn tell(
        &self,
        tx: &mut Tx<'_>,
        subject: PartyId,
        event: PartyEvent,
    ) -> Result<(), Fault> {
        self.outbox.write(tx, subject.to_string(), event).await?;
        Ok(())
    }
}
