// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Work for staff (operations.md §2.3, §4, §18). The owner of an item puts it into the queue in
//! its own transaction; it arrives at least once.

use kit_ids::{Instant, PartyId};

use super::operation;
use crate::{Access, Approval, Code, Effect, EntityRef, Module, NoError, Operation};

const ACCESS: &[Access] = &[Access::modules(
    &[
        Module::Wallets,
        Module::Movement,
        Module::Settlement,
        Module::Consent,
        Module::Identity,
        Module::Risk,
        Module::Onboarding,
        Module::Lending,
        Module::Agents,
        Module::Merchants,
        Module::Marketplace,
        Module::Support,
        Module::Migration,
    ],
    &[Approval::None],
)];
const PUT: Operation = Operation {
    effect: Effect::Writes,
    steps: &["put"],
    ..operation("Put", "StaffQueue.Put", ACCESS)
};
const WITHDRAW: Operation = Operation {
    effect: Effect::Writes,
    steps: &["withdraw"],
    ..operation("Withdraw", "StaffQueue.Withdraw", ACCESS)
};

crate::codes! {
    /// The queues, with who puts items into them.
    pub enum QueueKind {
        /// A person whose identity must be judged; of `onboarding`.
        IdentityReview = "QUEUE_KIND_IDENTITY_REVIEW", "identity_review";
        /// Somebody who asks for access again; of `identity`.
        RecoveryReview = "QUEUE_KIND_RECOVERY_REVIEW", "recovery_review";
        /// Movements that are held; of `risk`.
        HeldMovements = "QUEUE_KIND_HELD_MOVEMENTS", "held_movements";
        /// Wallets whose restriction must be judged; of `wallets`.
        WalletReview = "QUEUE_KIND_WALLET_REVIEW", "wallet_review";
        /// Signs of money laundering; of `risk`.
        AmlAlerts = "QUEUE_KIND_AML_ALERTS", "aml_alerts";
        /// Hits on a list of sanctions; of `risk`.
        ScreeningHits = "QUEUE_KIND_SCREENING_HITS", "screening_hits";
        /// Movements whose result nobody knows; of `movement`.
        UnknownMovements = "QUEUE_KIND_UNKNOWN_MOVEMENTS", "unknown_movements";
        /// Differences between two books; of `settlement`.
        Reconciliation = "QUEUE_KIND_RECONCILIATION", "reconciliation";
        /// Complaints; of `support`.
        Complaints = "QUEUE_KIND_COMPLAINTS", "complaints";
        /// Disputes with a network; of `support`.
        Disputes = "QUEUE_KIND_DISPUTES", "disputes";
        /// Applications for a loan; of `lending`.
        LoanReview = "QUEUE_KIND_LOAN_REVIEW", "loan_review";
        /// Borrowers who cannot pay; of `lending`.
        Hardship = "QUEUE_KIND_HARDSHIP", "hardship";
        /// Applications of agents; of `agents`.
        AgentReview = "QUEUE_KIND_AGENT_REVIEW", "agent_review";
        /// Applications of merchants; of `merchants`.
        MerchantReview = "QUEUE_KIND_MERCHANT_REVIEW", "merchant_review";
        /// Applications of partners; of `marketplace`.
        PartnerReview = "QUEUE_KIND_PARTNER_REVIEW", "partner_review";
        /// Requests about the own data; of `consent`.
        PrivacyRequests = "QUEUE_KIND_PRIVACY_REQUESTS", "privacy_requests";
        /// Reports of a fraud; of `risk`.
        FraudReports = "QUEUE_KIND_FRAUD_REPORTS", "fraud_reports";
        /// Records that cannot be taken over; of `migration`.
        MigrationExceptions = "QUEUE_KIND_MIGRATION_EXCEPTIONS", "migration_exceptions";
    }

    /// How urgent an item is, as its owner sees it.
    pub enum QueuePriority {
        /// At once.
        Critical = "QUEUE_PRIORITY_CRITICAL", "critical";
        /// Before the others.
        High = "QUEUE_PRIORITY_HIGH", "high";
        /// In its order.
        Normal = "QUEUE_PRIORITY_NORMAL", "normal";
        /// When there is time.
        Low = "QUEUE_PRIORITY_LOW", "low";
    }
}

crate::message! {
    /// One piece of work.
    pub struct QueueItem {
        /// Name of the item, chosen by its owner; the same for a repeat.
        id: Code,
        /// The queue.
        kind: QueueKind,
        /// What must be decided on, in the module of the owner.
        subject_id: EntityRef,
        /// The customer concerned.
        party_id: Option<PartyId>,
        /// How urgent it is.
        priority: QueuePriority,
        /// When it must be decided; the deadline of the queue if absent.
        deadline_at: Option<Instant>,
        /// Why it exists.
        reason_code: Code,
    }

    /// Request of `Put`.
    pub struct PutRequest {
        /// The item.
        item: QueueItem,
    }

    /// Answer of `Put`.
    pub struct PutResponse {}

    /// Request of `Withdraw`.
    pub struct WithdrawRequest {
        /// The item, which its owner no longer needs to have decided.
        id: Code,
    }

    /// Answer of `Withdraw`.
    pub struct WithdrawResponse {}
}

crate::interface! {
    /// The queues of staff. The module `operations` implements them; an owner writes the call
    /// into its outbox, in the transaction in which the reason arises.
    pub trait StaffQueue, QueueDoor, NoError {
        /// Puts an item into its queue.
        writes Put(PUT) fn put(PutRequest) -> PutResponse;
        /// Takes back an item that is not decided yet.
        writes Withdraw(WITHDRAW) fn withdraw(WithdrawRequest) -> WithdrawResponse;
    }
}

/// The samples of both operations: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("queue.json");

#[cfg(feature = "fake")]
crate::fake! {
    /// Takes items for staff and keeps nothing but their number.
    pub struct QueueFake for crate::shared::queue: StaffQueue(NoError);
        writes Put fn put(PutRequest) -> PutResponse;
        writes Withdraw fn withdraw(WithdrawRequest) -> WithdrawResponse;
}

/// The checks that every implementation passes, fake or real.
#[cfg(feature = "suite")]
pub async fn suite(bench: &impl crate::suite::Bench) -> Vec<String> {
    crate::suite::run::<_, NoError>(bench, OPERATIONS, CASES, &[]).await
}
