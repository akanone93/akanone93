// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What transfers abroad need of `remittance`. Nothing that comes back is taken on trust, and
//! the data of a receiver goes to the vault only.

use core::future::Future;

use kit_money::{Currency, Money};

use crate::ports::Answered;

/// A way to send abroad as `remittance.ListCorridors` reports it.
#[derive(Clone)]
pub struct Corridor {
    /// The country code.
    pub country: String,
    /// The methods.
    pub methods: Vec<String>,
    /// The data of sender (`payer.…`) and receiver (`payee.…`) that must be complete, by the
    /// names of `transfers.partyData`.
    pub required: Vec<String>,
    /// Whether the partner side is open and the institution has enabled it.
    pub open: bool,
    /// The most that one transfer may send.
    pub most: Money,
    /// The currency that the receiver gets.
    pub currency: Currency,
}

/// The data of a receiver abroad.
pub struct AbroadReceiver {
    /// The country code.
    pub country: String,
    /// The method.
    pub method: String,
    /// Each listed item and its value.
    pub fields: Vec<(String, String)>,
}

/// How far the partner is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RemitStatus {
    /// The order was accepted.
    Sent,
    /// Cash can be collected.
    Ready,
    /// The receiver has the money.
    PaidOut,
    /// The money comes back.
    Returned,
}

impl RemitStatus {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Ready => "ready",
            Self::PaidOut => "paid_out",
            Self::Returned => "returned",
        }
    }
}

/// What the partner holds of one transfer.
#[derive(Clone)]
pub struct RemitReport {
    /// The movement.
    pub movement_id: String,
    /// The order at the partner.
    pub partner_ref: String,
    /// What the receiver gets.
    pub amount: Money,
    /// How far it is.
    pub status: RemitStatus,
}

/// The answer to a cancellation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CancelOutcome {
    /// The order is cancelled and the money comes back.
    Cancelled,
    /// The money was collected before.
    PaidOut,
    /// No clear answer.
    Unclear,
}

/// `remittance`.
pub trait Remittances: Send + Sync {
    /// `remittance.ListCorridors`.
    fn corridors(&self) -> impl Future<Output = Answered<Vec<Corridor>>> + Send;
    /// Which of these items of the corridor, such as `payer.town`, are not among the verified
    /// data of the sender. They travel with the payment from there and are never typed.
    fn sender_lacks(
        &self,
        sender: &str,
        items: &[&str],
    ) -> impl Future<Output = Answered<Vec<String>>> + Send;
    /// Keeps the data of a receiver in the vault; the `xac_` reference.
    fn keep_receiver(
        &self,
        owner: &str,
        receiver: &AbroadReceiver,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send;
    /// `remittance.GetRemittance`.
    fn remittance(
        &self,
        movement: &str,
    ) -> impl Future<Output = Answered<Option<RemitReport>>> + Send;
    /// `remittance.CancelRemittance`.
    fn cancel_remittance(
        &self,
        movement: &str,
    ) -> impl Future<Output = Answered<CancelOutcome>> + Send;
}
