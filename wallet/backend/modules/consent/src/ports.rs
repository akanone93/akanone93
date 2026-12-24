// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others. The composition supplies it; every answer comes from
//! what the supplier already holds, without waiting. An unknown answer refuses.

use core::future::Future;
use core::pin::Pin;
use core::time::Duration;

use kit_ids::PartyId;

use crate::ConsentPurpose;

const DAY: u64 = 86_400;

/// The age of a person as `parties` knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Person {
    /// Of age.
    Adult,
    /// Below the majority age, with the active guardians.
    Minor(Vec<PartyId>),
}

/// The text that is current for a purpose in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// The text.
    pub id: String,
    /// Its version.
    pub version: String,
}

/// The settings of consent.md §9 that the built operations use.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    /// `consent.requestDeadline`.
    pub request_deadline: Duration,
    /// `consent.lifetime`, for every purpose but marketing and acceptances.
    pub lifetime: Duration,
    /// `consent.identityConfirmLifetime`.
    pub identity_confirm_lifetime: Duration,
    /// `consent.partTimeout`.
    pub part_timeout: Duration,
    /// `consent.exportLifetime`.
    pub export_lifetime: Duration,
    /// `consent.receiverNoticeRetry`.
    pub receiver_notice_retry: Duration,
    /// How long a retention run belongs to the program that works on it without a sign of life.
    pub retention_lease: Duration,
    /// `consent.reminderPoints`, in percent of the deadline.
    pub reminder_points: [u8; 2],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            request_deadline: Duration::from_secs(30 * DAY),
            lifetime: Duration::from_secs(365 * DAY),
            identity_confirm_lifetime: Duration::from_secs(14 * DAY),
            part_timeout: Duration::from_secs(DAY),
            export_lifetime: Duration::from_secs(30 * DAY),
            receiver_notice_retry: Duration::from_secs(3 * DAY),
            retention_lease: Duration::from_mins(5),
            reminder_points: [50, 80],
        }
    }
}

/// What the module asks about the world around it.
pub trait Ports: Send + Sync {
    /// The present settings.
    fn settings(&self) -> Settings;
    /// The current text of a purpose in this language, as `configuration` holds it.
    fn current_text(&self, purpose: ConsentPurpose, language: &str) -> Option<Text>;
    /// The age of a party; nothing if it is not known.
    fn person(&self, party: PartyId) -> Option<Person>;
    /// Whether this is the person's own signature or one-time code, taken at this outlet by
    /// the signed-in agent `caller` who belongs to it.
    fn agent_proof(&self, party: PartyId, caller: &str, outlet: &str, proof: &str) -> bool;
    /// Whether money, a loan or a dispute of this party is open; nothing if it is not known.
    fn open_matters(&self, party: PartyId) -> Option<bool>;
    /// Whether `onboarding` has closed the relationship; nothing if it is not known.
    fn relationship_closed(&self, party: PartyId) -> Option<bool>;
    /// Whether staff have checked the identity of this requester.
    fn identity_checked(&self, party: PartyId) -> bool;
    /// Whether a correction of this request has the evidence that it needs (CNS-048).
    fn correction_evidenced(&self, party: PartyId, request: &str) -> bool;
    /// The modules that hold personal data and owe a part of a copy.
    fn holders(&self) -> Vec<String>;
}

/// An answer that takes time.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the jobs of the module do outside. Each call can be made again.
pub trait Outside: Send + Sync {
    /// Tells a receiver of a withdrawal; true only when it has confirmed (CNS-022).
    fn tell_receiver<'a>(&'a self, receiver: &'a str, record: &'a str) -> Answer<'a, bool>;
    /// Makes the one encrypted file from the parts (CNS-045); its reference, or nothing.
    fn build_copy<'a>(
        &'a self,
        request: &'a str,
        parts: &'a [String],
    ) -> Answer<'a, Option<String>>;
    /// Deletes a file; true only when it is gone.
    fn delete_file<'a>(&'a self, file: &'a str) -> Answer<'a, bool>;
}
