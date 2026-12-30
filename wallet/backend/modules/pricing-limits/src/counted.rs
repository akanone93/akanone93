// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which limits of a country pack count each movement type of movement.md §15
//! (pricing-limits.md). A type without a mark counts in no limit of a debit; every type that
//! credits a wallet counts in its largest balance.

/// What a limit of a pack counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    /// Debits the customer.
    Debit,
    /// From customer to customer.
    P2p,
    /// To a merchant.
    Merchant,
    /// Cash handed in.
    CashIn,
    /// Cash handed out.
    CashOut,
    /// To a biller.
    Bill,
}

/// One movement type and the limits that count it.
#[derive(Debug, Clone, Copy)]
pub struct Kind {
    /// The type.
    pub name: &'static str,
    marks: &'static [Counted],
}

impl Kind {
    /// Whether limits of this sort count the type.
    #[must_use]
    pub fn counts(&self, counted: Counted) -> bool {
        self.marks.contains(&counted)
    }
}

const fn of(name: &'static str, marks: &'static [Counted]) -> Kind {
    Kind { name, marks }
}

use Counted::{Bill, CashIn, CashOut, Debit, Merchant, P2p};

/// Every movement type.
pub const KINDS: &[Kind] = &[
    of("own_transfer", &[Debit]),
    of("fx_conversion", &[Debit]),
    of("fee", &[Debit]),
    of("debt_recovery", &[Debit]),
    of("currency_replacement", &[Debit]),
    of("dormancy_transfer", &[Debit]),
    of("bank_transfer_out", &[Debit]),
    of("instant_out", &[Debit]),
    of("account_transfer", &[Debit]),
    of("remit_out", &[Debit]),
    of("network_debit", &[Debit]),
    of("reversal", &[Debit]),
    of("adjustment", &[Debit]),
    of("probe", &[Debit]),
    of("dispute_credit_back", &[Debit]),
    of("chargeback", &[Debit]),
    of("loan_repayment", &[Debit]),
    of("loan_cancellation", &[Debit]),
    of("loan_recovery", &[Debit]),
    of("savings_contribution", &[Debit]),
    of("deposit_open", &[Debit]),
    of("group_contribution", &[Debit]),
    of("points_redeem", &[Debit]),
    of("partner_payment", &[Debit]),
    of("card_payment", &[Debit]),
    of("p2p_transfer", &[Debit, P2p]),
    of("claim_transfer", &[Debit, P2p]),
    of("merchant_payment", &[Debit, Merchant]),
    of("cash_in", &[CashIn]),
    of("cash_out", &[Debit, CashOut]),
    of("card_withdrawal", &[Debit, CashOut]),
    of("bill_payment", &[Debit, Bill]),
    of("airtime_purchase", &[Debit, Bill]),
    of("prepaid_purchase", &[Debit, Bill]),
    of("bank_transfer_in", &[]),
    of("instant_in", &[]),
    of("remit_in", &[]),
    of("debit_collect", &[]),
    of("return", &[]),
    of("float_topup", &[]),
    of("float_withdrawal", &[]),
    of("float_transfer", &[]),
    of("commission_credit", &[]),
    of("commission_payout", &[]),
    of("merchant_payment_in", &[]),
    of("refund", &[]),
    of("settlement_payout", &[]),
    of("partner_payout", &[]),
    of("bulk_payment", &[]),
    of("card_topup", &[]),
    of("dispute_credit", &[]),
    of("loan_disbursement", &[]),
    of("loan_provision", &[]),
    of("loan_writeoff", &[]),
    of("savings_withdrawal", &[]),
    of("deposit_close", &[]),
    of("group_payout", &[]),
    of("interest", &[]),
    of("promotion_credit", &[]),
    of("points_earn", &[]),
    of("network_settlement", &[]),
    of("network_cost", &[]),
    of("income_withdrawal", &[]),
];
