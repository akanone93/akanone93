// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which movement may use which exit, and whose word it needs (`contracts/proofs.md` §13.2).
//!
//! The table is part of the program and no setting. A type, class or exit that does not stand
//! here is refused.

use proofs::{Exit, MovementType, ProofClass};

use ProofClass::{Card, Code, Company, Debit, Inbound, Mandate, Origin, Person, Rule, Staff};

/// Where the balances of customers lie.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// In the ledger of the cell. The exit `wallet` is closed.
    Native,
    /// In the bank's own system. Every posting there is an exit.
    Connected,
}

/// The classes whose evidence is needed together.
type Together = &'static [ProofClass];

const BY_PERSON: &[Together] = &[&[Person]];
const BY_PERSON_OR_MANDATE: &[Together] = &[&[Person], &[Mandate]];
const BY_PAYER: &[Together] = &[&[Person], &[Company], &[Mandate]];
const BY_PERSON_OR_COMPANY: &[Together] = &[&[Person], &[Company]];
const BY_RULE: &[Together] = &[&[Rule]];
const BY_STAFF: &[Together] = &[&[Staff]];
const BY_INBOUND: &[Together] = &[&[Inbound]];
const BY_LOAN: &[Together] = &[&[Person, Rule], &[Person, Staff]];

/// One line of the table: the classes, and the exits outside of the cell.
struct Line(&'static [Together], &'static [Exit]);

/// A new type of movement does not compile without its line.
const fn line(movement: MovementType) -> Line {
    use MovementType as M;
    match movement {
        M::OwnTransfer
        | M::FxConversion
        | M::SavingsWithdrawal
        | M::DepositOpen
        | M::LoanCancellation
        | M::PartnerPayment => Line(BY_PERSON_OR_MANDATE, &[]),
        M::P2pTransfer
        | M::SavingsContribution
        | M::GroupContribution
        | M::LoanRepayment
        | M::LoanRecovery => Line(BY_PAYER, &[]),
        M::ClaimTransfer | M::CashIn | M::FloatTransfer | M::PointsRedeem | M::GroupPayout => {
            Line(BY_PERSON, &[])
        }
        M::MerchantPayment => Line(&[&[Person], &[Company], &[Mandate], &[Code]], &[]),
        M::CashOut => Line(&[&[Person], &[Code]], &[Exit::Cash]),
        M::BankTransferOut | M::AccountTransfer | M::FloatWithdrawal => {
            Line(BY_PAYER, &[Exit::Bank])
        }
        M::InstantOut => Line(BY_PAYER, &[Exit::Network]),
        M::NetworkDebit => Line(&[&[Mandate], &[Debit]], &[Exit::Network]),
        M::RemitOut => Line(BY_PERSON_OR_COMPANY, &[Exit::Abroad]),
        M::BillPayment | M::AirtimePurchase | M::PrepaidPurchase => Line(BY_PAYER, &[Exit::Biller]),
        M::BulkPayment => Line(
            &[&[Company]],
            &[Exit::Bank, Exit::Network, Exit::Abroad, Exit::Biller],
        ),
        M::SettlementPayout => Line(BY_RULE, &[Exit::Settlement]),
        M::Refund => Line(
            &[&[Person, Origin], &[Company, Origin]],
            &[Exit::Network, Exit::Card],
        ),
        M::LoanDisbursement => Line(BY_LOAN, &[Exit::Bank, Exit::Settlement]),
        M::BankTransferIn | M::FloatTopup => Line(BY_PERSON, &[Exit::Bank]),
        M::InstantIn
        | M::RemitIn
        | M::DebitCollect
        | M::MerchantPaymentIn
        | M::CardTopup
        | M::PartnerPayout
        | M::Return
        | M::Chargeback => Line(BY_INBOUND, &[]),
        M::CardPayment | M::CardWithdrawal => Line(&[&[Card]], &[Exit::Card]),
        M::OnlineApproval => Line(&[&[Person, Card]], &[Exit::Card]),
        M::CurrencyReplacement
        | M::Fee
        | M::Interest
        | M::LoanProvision
        | M::CommissionCredit
        | M::CommissionPayout
        | M::PromotionCredit
        | M::PointsEarn
        | M::DormancyTransfer
        | M::DebtRecovery
        | M::Probe => Line(BY_RULE, &[]),
        M::DepositClose => Line(&[&[Person], &[Rule]], &[]),
        M::DisputeCredit | M::DisputeCreditBack => Line(&[&[Rule], &[Staff]], &[]),
        M::Reversal => Line(&[&[Staff], &[Origin]], &[]),
        M::Adjustment | M::LoanWriteoff => Line(BY_STAFF, &[]),
        M::NetworkSettlement | M::NetworkCost | M::IncomeWithdrawal => {
            Line(BY_STAFF, &[Exit::Settlement])
        }
    }
}

/// The classes of a posting in the bank's own system, where they differ from the line: a refund
/// inside needs no origin, and incoming money its statement.
const fn posting(movement: MovementType) -> &'static [Together] {
    match movement {
        MovementType::Refund => &[&[Person], &[Company], &[Person, Origin], &[Company, Origin]],
        MovementType::BankTransferIn | MovementType::FloatTopup => &[&[Person], &[Inbound]],
        MovementType::OnlineApproval => &[],
        other => line(other).0,
    }
}

/// The classes whose evidence a movement needs together, if it may use this exit, if the
/// instruction names one of them, and if exactly their evidence was given. The class `rule` has no
/// evidence of its own, and signatures of staff may stand beside it.
pub(crate) fn needed(
    (movement, exit, mode): (MovementType, Exit, Mode),
    named: ProofClass,
    given: &[ProofClass],
) -> Option<Together> {
    let Line(classes, exits) = line(movement);
    let classes = match (exit, mode) {
        (Exit::Wallet, Mode::Connected) => posting(movement),
        (Exit::Wallet, Mode::Native) => return None,
        _ if exits.contains(&exit) => classes,
        _ => return None,
    };
    let fits = |together: &&Together| {
        let ruled = together.contains(&Rule);
        together.contains(&named)
            && together
                .iter()
                .all(|class| *class == Rule || given.contains(class))
            && given
                .iter()
                .all(|class| together.contains(class) || (ruled && *class == Staff))
    };
    classes.iter().find(fits).copied()
}

#[cfg(test)]
#[path = "tests/table.rs"]
mod tests;
