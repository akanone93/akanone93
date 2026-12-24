// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The acts that a person can confirm, and what a content of each must hold.

use super::declared::Subject;
use super::reference::ReferenceKind;
use super::row::{Row, RowKey, RowType, RowValue};
use crate::kinds::person::PinPurpose;
use crate::words::{Hash, PartyId, Word as _};
use crate::{Channel, Refusal};
use alloc::vec::Vec;

codes! {
    /// What happens when a person confirms. An act outside of this list is refused.
    pub enum ActCode {
        /// Money to somebody else.
        PaymentSend = "payment_send",
        /// Money between own wallets.
        PaymentOwn = "payment_own",
        /// Payment in a shop.
        PaymentShop = "payment_shop",
        /// Payment of a bill or a prepaid service.
        PaymentBill = "payment_bill",
        /// Purchase of airtime.
        PaymentAirtime = "payment_airtime",
        /// Payment to a partner.
        PaymentPartner = "payment_partner",
        /// Money from an own account elsewhere.
        PaymentIn = "payment_in",
        /// The receiver claims money.
        PaymentClaim = "payment_claim",
        /// Money back to a payer.
        PaymentRefund = "payment_refund",
        /// An agent takes cash for a customer.
        CashIn = "cash_in",
        /// A customer takes cash.
        CashOut = "cash_out",
        /// An agent hands over cash for the code of a customer.
        CashHandOver = "cash_hand_over",
        /// Float to another float.
        FloatSend = "float_send",
        /// Float to an account at a bank.
        FloatWithdraw = "float_withdraw",
        /// Repayment of a loan.
        LoanRepay = "loan_repay",
        /// End of a loan within the right to cancel.
        LoanCancel = "loan_cancel",
        /// Money into a goal, group or deposit.
        SavingsPutIn = "savings_put_in",
        /// Money out of a goal, group or deposit.
        SavingsTakeOut = "savings_take_out",
        /// Use of points.
        PointsRedeem = "points_redeem",
        /// A container of payments.
        PaymentFile = "payment_file",
        /// Repeated payments.
        Mandate = "mandate",
        /// The contract of a loan.
        LoanAccept = "loan_accept",
        /// Another contract or terms.
        Document = "document",
        /// The making of a payer code.
        PayerCode = "payer_code",
        /// An online card payment.
        CardOnline = "card_online",
        /// Payout at once of an open batch.
        PayoutNow = "payout_now",
        /// Every other operation that needs an approval.
        Change = "change",
        /// Enrolment of a phone.
        PhoneAdd = "phone_add",
        /// Sign-in.
        SignIn = "sign_in",
        /// Private pages on USSD.
        View = "view",
        /// First entry of a new PIN.
        PinNew = "pin_new",
        /// Second entry of a new PIN.
        PinAgain = "pin_again",
        /// The present PIN beside a new one.
        PinPresent = "pin_present",
    }
}

/// The place of one row in a content.
pub(super) struct Slot {
    key: RowKey,
    types: &'static [RowType],
    must: bool,
}

const fn must(key: RowKey, types: &'static [RowType]) -> Slot {
    Slot {
        key,
        types,
        must: true,
    }
}

const fn may(key: RowKey, types: &'static [RowType]) -> Slot {
    Slot {
        key,
        types,
        must: false,
    }
}

const AMOUNT: &[RowType] = &[RowType::Amount];
const CODE: &[RowType] = &[RowType::Code];
const NAME: &[RowType] = &[RowType::Name];
const NUMBER: &[RowType] = &[RowType::Number];
const TEXT: &[RowType] = &[RowType::Text];
const PLACE: &[RowType] = &[RowType::Phone, RowType::Account];
const DATE: &[RowType] = &[RowType::Date];
const ANY: &[RowType] = &[
    RowType::Amount,
    RowType::Account,
    RowType::Phone,
    RowType::Date,
    RowType::Instant,
    RowType::Schedule,
    RowType::Percent,
    RowType::Number,
    RowType::Code,
    RowType::Name,
    RowType::Text,
];

const PAYMENT: &[Slot] = &[
    must(RowKey::Amount, AMOUNT),
    must(RowKey::ToAccount, PLACE),
    may(RowKey::ToName, NAME),
    may(RowKey::NameCheck, CODE),
    may(RowKey::Charges, AMOUNT),
    may(RowKey::Total, AMOUNT),
    may(RowKey::Received, AMOUNT),
    may(RowKey::Rate, TEXT),
    may(RowKey::Date, DATE),
    may(RowKey::From, TEXT),
];
const PAYMENT_FILE: &[Slot] = &[
    must(RowKey::Count, NUMBER),
    must(RowKey::Total, AMOUNT),
    must(RowKey::File, TEXT),
];
const MANDATE: &[Slot] = &[
    must(RowKey::ToAccount, PLACE),
    must(RowKey::ToName, NAME),
    must(RowKey::Most, AMOUNT),
    must(RowKey::Schedule, &[RowType::Schedule]),
];
const LOAN_ACCEPT: &[Slot] = &[
    must(RowKey::Amount, AMOUNT),
    must(RowKey::Total, AMOUNT),
    must(RowKey::LastDay, DATE),
];
const DOCUMENT: &[Slot] = &[must(RowKey::Document, CODE), must(RowKey::Pages, NUMBER)];
const PAYER_CODE: &[Slot] = &[
    must(RowKey::Purpose, CODE),
    must(RowKey::Most, AMOUNT),
    may(RowKey::ToAccount, PLACE),
];
const CARD_ONLINE: &[Slot] = &[
    must(RowKey::Card, &[RowType::Account]),
    must(RowKey::Amount, AMOUNT),
    must(RowKey::ToName, NAME),
    must(RowKey::Country, CODE),
    may(RowKey::Total, AMOUNT),
];
const PAYOUT_NOW: &[Slot] = &[
    must(RowKey::Amount, AMOUNT),
    must(RowKey::Charges, AMOUNT),
    must(RowKey::ToAccount, &[RowType::Account]),
    must(RowKey::Day, DATE),
];
const CHANGE: &[Slot] = &[
    must(RowKey::Subject, CODE),
    may(RowKey::OldValue, ANY),
    must(RowKey::NewValue, ANY),
];
const PHONE_ADD: &[Slot] = &[
    must(RowKey::Phone, TEXT),
    must(RowKey::PhoneKey, TEXT),
    may(RowKey::ApprovalKey, TEXT),
];

/// Rows of a payment that stand together or not at all.
const PAIRS: [(RowKey, RowKey); 2] = [
    (RowKey::Charges, RowKey::Total),
    (RowKey::Received, RowKey::Rate),
];

impl ActCode {
    const fn slots(self) -> &'static [Slot] {
        match self {
            Self::PaymentFile => PAYMENT_FILE,
            Self::Mandate => MANDATE,
            Self::LoanAccept => LOAN_ACCEPT,
            Self::Document => DOCUMENT,
            Self::PayerCode => PAYER_CODE,
            Self::CardOnline => CARD_ONLINE,
            Self::PayoutNow => PAYOUT_NOW,
            Self::Change => CHANGE,
            Self::PhoneAdd => PHONE_ADD,
            Self::SignIn | Self::View | Self::PinNew | Self::PinAgain | Self::PinPresent => &[],
            _ => PAYMENT,
        }
    }

    /// Whether it is an act of the first table of the contract: one payment.
    pub(super) const fn is_payment(self) -> bool {
        matches!(
            self,
            Self::PaymentSend
                | Self::PaymentOwn
                | Self::PaymentShop
                | Self::PaymentBill
                | Self::PaymentAirtime
                | Self::PaymentPartner
                | Self::PaymentIn
                | Self::PaymentClaim
                | Self::PaymentRefund
                | Self::CashIn
                | Self::CashOut
                | Self::CashHandOver
                | Self::FloatSend
                | Self::FloatWithdraw
                | Self::LoanRepay
                | Self::LoanCancel
                | Self::SavingsPutIn
                | Self::SavingsTakeOut
                | Self::PointsRedeem
        )
    }

    /// The purpose for which the PIN is asked. It follows from the act and from nothing else.
    #[must_use]
    pub const fn purpose(self) -> PinPurpose {
        match self {
            Self::SignIn => PinPurpose::SignIn,
            Self::View => PinPurpose::View,
            Self::PinNew | Self::PinAgain | Self::PinPresent => PinPurpose::Change,
            _ => PinPurpose::Approve,
        }
    }

    /// Whether it can be confirmed on this channel. `view` exists on USSD only.
    pub(super) const fn is_on(self, channel: Channel) -> bool {
        match self {
            Self::PaymentFile
            | Self::Mandate
            | Self::Document
            | Self::CardOnline
            | Self::PayoutNow
            | Self::PhoneAdd
            | Self::SignIn => !matches!(channel, Channel::Ussd),
            Self::View => matches!(channel, Channel::Ussd),
            _ => true,
        }
    }

    /// Whether the content names a document, a tree of items or an envelope. An enrolment does so
    /// at a registration only, where it takes the place of the second entry of the new PIN.
    const fn has_hash(self, reference: ReferenceKind) -> bool {
        if matches!(self, Self::PhoneAdd) {
            return matches!(reference, ReferenceKind::Registration);
        }
        matches!(
            self,
            Self::PaymentFile
                | Self::LoanAccept
                | Self::Document
                | Self::PinAgain
                | Self::PinPresent
        )
    }

    /// Whether the act can, or must, name another person for whom it is confirmed. A hand-over of
    /// cash is always for somebody; a sign-in never is.
    pub(super) const fn may_be_for(self, named: bool) -> bool {
        match self {
            Self::CashHandOver => named,
            Self::SignIn | Self::View => !named,
            _ => true,
        }
    }

    const fn references(self) -> &'static [ReferenceKind] {
        match self {
            Self::PaymentFile => &[ReferenceKind::Container],
            Self::Mandate => &[ReferenceKind::Mandate],
            Self::LoanAccept => &[ReferenceKind::Quote, ReferenceKind::Approval],
            Self::Document
            | Self::PayerCode
            | Self::CardOnline
            | Self::PayoutNow
            | Self::Change => &[ReferenceKind::Approval],
            Self::SignIn | Self::View => &[ReferenceKind::Session],
            Self::PhoneAdd | Self::PinNew | Self::PinAgain | Self::PinPresent => &[
                ReferenceKind::Session,
                ReferenceKind::Registration,
                ReferenceKind::Approval,
            ],
            _ => &[ReferenceKind::Quote],
        }
    }

    /// Whether a content of this act has these parts: every row that must be there, no other one,
    /// in the order of the contract, with the right type. Writer and reader both ask here.
    pub(super) fn takes(self, rows: &[Row], reference: ReferenceKind, hash: Option<Hash>) -> bool {
        let mut left = rows.iter().peekable();
        for slot in self.slots() {
            match left.next_if(|row| row.key == slot.key) {
                Some(row) if slot.types.contains(&row.value.kind()) && row.is_listed() => {}
                None if !slot.must => {}
                _ => return false,
            }
        }
        left.next().is_none()
            && hash.is_some() == self.has_hash(reference)
            && self.references().contains(&reference)
            && (!self.is_payment() || PAIRS.iter().all(|(one, other)| paired(rows, *one, *other)))
            && (self != Self::Change || is_declared(rows))
    }
}

pub(super) fn find(rows: &[Row], key: RowKey) -> Option<&RowValue> {
    rows.iter().find(|row| row.key == key).map(|row| &row.value)
}

fn paired(rows: &[Row], one: RowKey, other: RowKey) -> bool {
    find(rows, one).is_some() == find(rows, other).is_some()
}

fn is_declared(rows: &[Row]) -> bool {
    let subject = find(rows, RowKey::Subject)
        .and_then(|code| Subject::read(&code.write()).ok())
        .zip(find(rows, RowKey::NewValue));
    subject.is_some_and(|(subject, new)| subject.takes(find(rows, RowKey::OldValue), new))
}

/// What the function `content` asks of the facts of an act. Not public by name, so that no other
/// crate can add an act.
pub trait Rows {
    /// The act.
    #[doc(hidden)]
    fn code(&self) -> Result<ActCode, Refusal>;
    /// The rows in the order of the contract, for this channel.
    #[doc(hidden)]
    fn rows(&self, channel: Channel) -> Result<Vec<Row>, Refusal>;
    /// The document, tree of items or envelope.
    #[doc(hidden)]
    fn hash(&self) -> Option<Hash> {
        None
    }
    /// The person for whom somebody else confirms.
    #[doc(hidden)]
    fn for_party(&self) -> Option<&PartyId> {
        None
    }
    /// The phone key that alone may sign this content.
    #[doc(hidden)]
    fn signer(&self) -> Option<Hash> {
        None
    }
}

/// The facts of an act that a person can confirm. Only this library has acts.
pub trait Act: Rows {}

impl<T: Rows> Act for T {}
