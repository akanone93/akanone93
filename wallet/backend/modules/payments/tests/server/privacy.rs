// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! No name, number or shop text leaves in a refusal. The events of every test are searched when
//! its world ends (`world.rs`).

use kit_contract::Code;
use kit_money::Money;
use payments::PaymentError;

/// Does not compile once a refusal can carry anything but a sum or the code of a field.
fn holds_no_text(error: &PaymentError) {
    use PaymentError as E;
    match error {
        E::ReferenceFormat { field } => {
            let _: &Code = field;
        }
        E::AmountNotAllowed { minimum, maximum } => {
            let _: (&Option<Money>, &Option<Money>) = (minimum, maximum);
        }
        E::ProductChanged { price } => {
            let _: &Option<Money> = price;
        }
        E::BillerNotAvailable
        | E::ReferenceUnknown
        | E::NothingToPay
        | E::BillerNoAnswer
        | E::BillCheckExpired
        | E::TooManyChecks
        | E::AlreadyBeingPaid
        | E::ResendLimit
        | E::TokenNotReady
        | E::ConfirmationNeeded
        | E::AutopayNotPossible
        | E::AutopayApprovalNeeded
        | E::RunAlreadySent
        | E::OperatorNotFound
        | E::IrreversibleConfirmation
        | E::PersonalCode
        | E::CodeNotPayable
        | E::CodeNotSupported
        | E::TipNotAllowed
        | E::DebitNotReclaimable
        | E::ProgramNotAllowed
        | E::ProgramWaits
        | E::ProgramPaymentClosed
        | E::ProgramTerms => {}
    }
}

#[test]
fn a_refusal_names_a_field_or_a_sum_and_nothing_else() {
    holds_no_text(&PaymentError::NothingToPay);
}
