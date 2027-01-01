// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What onboarding needs from other modules. Every answer that is missing stays unknown:
//! `None` is never read as a yes. Every change asked for here is safe to ask again for the
//! same application, because a stopped program repeats it.

use core::future::Future;

use kit_contract::shared::closure::Obligation;
use kit_contract::{Module, Refused, Wire};
use kit_ids::{ApplicationId, BusinessDate, CaseId, Instant, PartyId, StaffId, VerificationId};

use crate::ports_people::{Agents, BankLink, Relations};
use crate::{OnboardingDocumentKind, OnboardingKind};

/// The rules of the country pack and the settings (`configuration`).
#[derive(Clone, Debug)]
pub struct Pack {
    /// Country of the pack.
    pub country: String,
    /// Levels that the pack defines, from the lowest to the highest.
    pub levels: Vec<String>,
    /// Levels that `levels.used` names.
    pub levels_used: Vec<String>,
    /// Rules of the journeys.
    pub journeys: Vec<JourneyRule>,
    /// Languages in which the applicant can be spoken to and the terms exist.
    pub languages: Vec<String>,
    /// Version of the terms that are in force.
    pub terms_version: String,
    /// Purposes of consent that may be asked for.
    pub purposes: Vec<(String, String)>,
    /// Lowest age of a new customer, in years.
    pub minimum_age: u16,
    /// The rule for minors; `None` where the country allows none.
    pub minor: Option<MinorRule>,
    /// Today's business date.
    pub today: BusinessDate,
    /// The level that each class of bank data supports, as `(class, level)` (`ONB-052`).
    pub link_levels: Vec<(String, String)>,
    /// `onboarding.reviewFallbackLevel`.
    pub review_fallback_level: String,
    /// Values of the settings `onboarding.*`.
    pub settings: Settings,
}

/// What the country pack states about minors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MinorRule {
    /// Lowest age of a minor who may be registered.
    pub lowest_age: u16,
    /// Below this age a guardian is needed.
    pub guardian_below: u16,
}

/// What the pack states for a kind of application and a level.
#[derive(Clone, Debug, Default)]
pub struct JourneyRule {
    /// Kind of application, as its word.
    pub kind: String,
    /// Level aimed at.
    pub level: String,
    /// Steps that a journey must hold.
    pub mandatory: Vec<String>,
    /// Steps that may be left out under a simplified check.
    pub simplified_omits: Vec<String>,
    /// The first step of each pair stands before the second.
    pub before: Vec<(String, String)>,
    /// Steps that became mandatory and are added to open applications.
    pub added: Vec<String>,
    /// Whether the country allows the simplified check.
    pub simplified: bool,
}

/// The settings of the module (onboarding.md §9); times in milliseconds.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// `onboarding.codeLength`, 6 to 8.
    pub code_length: u32,
    /// `onboarding.codeLifetime`.
    pub code_lifetime: i64,
    /// `onboarding.codeTries`.
    pub code_tries: i32,
    /// `onboarding.codesPerDay`.
    pub codes_per_day: i32,
    /// `onboarding.maxAttempts`.
    pub max_attempts: i32,
    /// `onboarding.applicationLifetime`.
    pub application_lifetime: i64,
    /// `onboarding.unfinishedRetention`.
    pub unfinished_retention: i64,
    /// `onboarding.enquiryInterval`.
    pub enquiry_interval: i64,
    /// `flow.staffAfter`, in milliseconds.
    pub staff_after: i64,
    /// `onboarding.checkWait`.
    pub check_wait: i64,
    /// `onboarding.reviewDeadline`, business days turned into time by the calendar.
    pub review_deadline: i64,
    /// `onboarding.closureWait`.
    pub closure_wait: i64,
    /// `onboarding.closureNotice`; the value of the country, never below its minimum.
    pub closure_notice: i64,
    /// `onboarding.formerAccess`.
    pub former_access: i64,
    /// `onboarding.reviewInterval` for a high rating, in days.
    pub review_days_high: i32,
    /// The same for a medium rating.
    pub review_days_medium: i32,
    /// The same for a low rating.
    pub review_days_low: i32,
    /// `onboarding.reviewReminder`, in days.
    pub review_reminder_days: i32,
    /// `onboarding.reviewGrace`, in days.
    pub review_grace_days: i32,
    /// `onboarding.assistedPerDay`.
    pub assisted_per_day: i32,
    /// `onboarding.handoverLifetime`.
    pub handover_lifetime: i64,
    /// Largest image or recording, in bytes.
    pub max_image_bytes: u64,
}

/// What the register or a document says about a person.
#[derive(Clone, PartialEq, Eq)]
pub struct Identity {
    /// Identity number.
    pub number: String,
    /// Name as shown.
    pub name: String,
    /// Date of birth, `YYYY-MM-DD`.
    pub date_of_birth: String,
}

impl core::fmt::Debug for Identity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Identity")
    }
}

/// One call to a connector. The same reference is the same request.
pub struct CheckRequest {
    /// The verification, which makes the call safe to repeat.
    pub reference: VerificationId,
    /// `register`, `document` or `face`.
    pub kind: &'static str,
    /// Identity number, for the register.
    pub identity_number: Option<String>,
    /// Date of birth, where it was given.
    pub date_of_birth: Option<String>,
    /// The pictures or recordings, in clear for this call only.
    pub images: Vec<(OnboardingDocumentKind, Vec<u8>)>,
}

/// What a connector answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckAnswer {
    /// Passed, with what the register or the document says.
    Passed(Option<Identity>),
    /// Failed; `unreadable` if the picture could not be read.
    Failed {
        /// The picture is unreadable.
        unreadable: bool,
    },
    /// Staff have to judge.
    Unclear,
    /// No answer.
    Unavailable,
}

/// The connectors `registry` and `identity_verification` (`ONB-020`).
pub trait Checks {
    /// Whether the connector of `identity_verification` declares a certified supplier that
    /// detects pictures, videos, masks and injected streams (`ONB-024`).
    fn certified(&self) -> bool;
    /// Asks the connector.
    fn check(&self, request: CheckRequest) -> impl Future<Output = CheckAnswer> + Send;
}

/// The configuration of the country.
pub trait Rules {
    /// The pack in force; `None` if it cannot be read.
    fn pack(&self) -> impl Future<Output = Option<Pack>> + Send;
    /// Whether the institution serves this country, or this region of it: the refusal of
    /// `configuration` if not, and nothing if nobody can say (`CFG-064`).
    fn place(
        &self,
        country: &str,
        region: Option<&str>,
    ) -> impl Future<Output = Option<Result<(), Refused>>> + Send;
}

/// The module `parties`.
pub trait Parties {
    /// Creates the prospect of an application, or returns the one already made for it.
    fn prospect(
        &self,
        application: ApplicationId,
        name: &str,
        date_of_birth: &str,
    ) -> impl Future<Output = Option<PartyId>> + Send;
    /// Takes the register data into the record (`ONB-021`).
    fn record_register(
        &self,
        party: PartyId,
        data: &Identity,
    ) -> impl Future<Output = Option<()>> + Send;
    /// Another party, not `erased`, with this identity number; `Some(None)` if there is none.
    fn holder_of(
        &self,
        identity_number: &str,
        except: PartyId,
    ) -> impl Future<Output = Option<Option<PartyId>>> + Send;
    /// The level of the party now.
    fn level_of(&self, party: PartyId) -> impl Future<Output = Option<String>> + Send;
    /// Sets the party `active`.
    fn activate(&self, party: PartyId) -> impl Future<Output = Option<()>> + Send;
    /// Sets the level.
    fn set_level(&self, party: PartyId, level: &str) -> impl Future<Output = Option<()>> + Send;
}

/// What the screening answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenResult {
    /// Nothing found.
    Clear,
    /// Staff have to judge; `list` if a list was matched.
    Unclear {
        /// A list was matched.
        list: bool,
    },
    /// The screening did not run.
    Unavailable,
}

/// The rating of a customer by `risk`, which sets how often the data is reviewed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewRating {
    /// Low risk.
    Low,
    /// Medium risk.
    Medium,
    /// High risk.
    High,
}

impl ReviewRating {
    /// The word as the database holds it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// The module `risk`.
pub trait Screening {
    /// Screens the person.
    fn screen(&self, party: PartyId) -> impl Future<Output = ScreenResult> + Send;
    /// The rating of the party; `None` if not known.
    fn rating(&self, party: PartyId) -> impl Future<Output = Option<ReviewRating>> + Send;
    /// Whether the rating of the party is high; `None` if not known.
    fn high_rating(&self, party: PartyId) -> impl Future<Output = Option<bool>> + Send;
}

/// The module `wallets`.
pub trait Wallets {
    /// Opens the first wallet, once for an application, and returns its ID.
    fn open_first(
        &self,
        party: PartyId,
        application: ApplicationId,
    ) -> impl Future<Output = Option<String>> + Send;
}

/// The module `consent`.
pub trait Consents {
    /// Records the acceptance of a text for one purpose in the version shown (`ONB-042`), in
    /// the language that the applicant chose; nothing if they chose none. The terms are the
    /// purpose `terms`.
    fn give(
        &self,
        party: PartyId,
        application: ApplicationId,
        language: Option<&str>,
        purpose: &str,
        version: &str,
    ) -> impl Future<Output = Option<()>> + Send;

    /// Whether this person consents to the purpose now; nothing if that cannot be said.
    fn agreed(&self, party: PartyId, purpose: &str) -> impl Future<Output = Option<bool>> + Send;
}

/// A message to the applicant. No message states a reason, list or rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The waiting check has an answer; the journey can continue.
    Continue,
    /// Staff look at the application until this time, in milliseconds since 1970.
    InReview(i64),
    /// The neutral refusal that names the right to visit a branch.
    Refused,
    /// A closing was asked for; it takes effect at this time, in milliseconds since 1970.
    ClosingAsked(i64),
    /// The closing was undone.
    ClosingUndone,
    /// Something must be settled; the relationship is not closed.
    ClosingHeld,
    /// The relationship is closed.
    Closed,
    /// The data of the customer has to be reviewed.
    ReviewDue,
    /// A minor has come of age; the steps of an adult are missing.
    AdultSteps,
    /// Registration is done.
    Completed,
}

/// The module `messages`.
pub trait Messages {
    /// Sends the one-time code.
    fn send_code(&self, phone: &str, code: &str) -> impl Future<Output = ()> + Send;
    /// Tells the applicant.
    fn notify(&self, application: ApplicationId, notice: Notice)
    -> impl Future<Output = ()> + Send;
    /// Tells a customer.
    fn notify_party(&self, party: PartyId, notice: Notice) -> impl Future<Output = ()> + Send;
}

/// A step of the end of a relationship, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EndStep {
    /// `ClosureParticipant.Close` of `wallets`.
    Wallets,
    /// `ClosureParticipant.Close` of `cards`.
    Cards,
    /// `ClosureParticipant.Close` of every other participant.
    Others,
    /// `identity.BlockAccess`.
    Sessions,
    /// The party becomes `closed`.
    Party,
    /// Deletion under the rules of `consent`.
    Deletion,
}

impl EndStep {
    /// The word as the database holds it.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Wallets => "wallets",
            Self::Cards => "cards",
            Self::Others => "others",
            Self::Sessions => "sessions",
            Self::Party => "party",
            Self::Deletion => "deletion",
        }
    }
}

/// The modules that did not answer. Silence is never "nothing is open" (`ONB-081`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Silent(pub Vec<Module>);

/// What the end of a relationship needs from the modules that hold something of the customer.
pub trait Leaving {
    /// Every obligation of every participant, or the names of the modules that did not answer.
    fn obligations(
        &self,
        party: PartyId,
    ) -> impl Future<Output = Result<Vec<Obligation>, Silent>> + Send;
    /// `wallet.SetRestriction` in both directions for this closing, set or lifted. A lift
    /// touches no restriction of another closing or cause.
    fn restrict(
        &self,
        party: PartyId,
        closure: CaseId,
        on: bool,
    ) -> impl Future<Output = Option<()>> + Send;
    /// One step of the end. A repeat carries the same key and has no further effect. The names
    /// of the modules that did not answer or have not finished mean that the step may or may
    /// not have happened. `history_until` is given with the
    /// deletion: the history stays accessible until then (`ONB-076`).
    fn end(
        &self,
        step: EndStep,
        party: PartyId,
        closure: CaseId,
        key: [u8; 16],
        history_until: Option<Instant>,
    ) -> impl Future<Output = Result<(), Silent>> + Send;
}

/// The object store and the retention rule of `consent.retention`.
pub trait Vault {
    /// Stores bytes that are sealed already and returns their reference.
    fn put(&self, sealed: Vec<u8>) -> impl Future<Output = Option<String>> + Send;
    /// Reads them.
    fn get(&self, reference: &str) -> impl Future<Output = Option<Vec<u8>>> + Send;
    /// Deletes them; also if they are gone already.
    fn delete(&self, reference: &str) -> impl Future<Output = Option<()>> + Send;
    /// The picture with the watermark of the viewer; `None` if it cannot be marked.
    fn watermark(&self, plain: &[u8], viewer: StaffId) -> Option<Vec<u8>>;
    /// The day on which an image of today must be deleted.
    fn delete_after(&self) -> impl Future<Output = Option<BusinessDate>> + Send;
}

/// The staff, their relations and their queue `identity_review`.
pub trait Staff {
    /// Whether the person of the staff is the applicant, a relative or the one who captured
    /// the application; `None` if not known.
    fn conflicted(
        &self,
        staff: StaffId,
        party: Option<PartyId>,
        application: ApplicationId,
    ) -> impl Future<Output = Option<bool>> + Send;
    /// Puts the case into `identity_review`; once for an application and deadline.
    fn queue(
        &self,
        application: ApplicationId,
        party: Option<PartyId>,
        deadline: i64,
    ) -> impl Future<Output = Option<()>> + Send;
    /// Alerts staff that the deadline passed.
    fn overdue(&self, application: ApplicationId) -> impl Future<Output = ()> + Send;
    /// Whether the person of the staff is the customer or a relative; `None` if not known.
    fn related(&self, staff: StaffId, party: PartyId) -> impl Future<Output = Option<bool>> + Send;
    /// Alerts staff that a closing cannot go on.
    fn closure_held(&self, closure: CaseId) -> impl Future<Output = ()> + Send;
    /// Alerts staff that a closing waits for this module, `flow.staffAfter` after it began.
    fn closure_silent(&self, closure: CaseId, module: &str) -> impl Future<Output = ()> + Send;
}

/// Everything that the module needs from others.
pub trait Ports:
    Checks
    + Rules
    + Parties
    + Screening
    + Wallets
    + Consents
    + Messages
    + Vault
    + Staff
    + Leaving
    + BankLink
    + Agents
    + Relations
    + Send
    + Sync
    + 'static
{
}

impl<P> Ports for P where
    P: Checks
        + Rules
        + Parties
        + Screening
        + Wallets
        + Consents
        + Messages
        + Vault
        + Staff
        + Leaving
        + BankLink
        + Agents
        + Relations
        + Send
        + Sync
        + 'static
{
}

/// The kind of application as the rules name it.
pub(crate) fn kind_word(kind: OnboardingKind) -> String {
    let written = kind.write();
    let word = written.as_str().unwrap_or_default();
    let word = word.strip_prefix("ONBOARDING_KIND_").unwrap_or_default();
    word.to_ascii_lowercase()
}
