// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every type of movement, and the act by which a person confirms it.

use super::acts::ActCode;

codes! {
    /// The types of movements, with `online_approval`, which is none but needs a permit.
    pub enum MovementType {
        /// Between own wallets.
        OwnTransfer = "own_transfer",
        /// Into another currency.
        FxConversion = "fx_conversion",
        /// Out of a goal.
        SavingsWithdrawal = "savings_withdrawal",
        /// Into a new deposit.
        DepositOpen = "deposit_open",
        /// End of a loan within the right to cancel.
        LoanCancellation = "loan_cancellation",
        /// To another customer.
        P2pTransfer = "p2p_transfer",
        /// Into a goal.
        SavingsContribution = "savings_contribution",
        /// Into a group.
        GroupContribution = "group_contribution",
        /// Of a loan.
        LoanRepayment = "loan_repayment",
        /// Of a loan that was written off.
        LoanRecovery = "loan_recovery",
        /// To a phone number without a wallet.
        ClaimTransfer = "claim_transfer",
        /// In a shop.
        MerchantPayment = "merchant_payment",
        /// Cash into a wallet.
        CashIn = "cash_in",
        /// Between floats.
        FloatTransfer = "float_transfer",
        /// Cash out of a wallet.
        CashOut = "cash_out",
        /// To an account at a bank.
        BankTransferOut = "bank_transfer_out",
        /// From an account at a bank to another.
        AccountTransfer = "account_transfer",
        /// Float to an account at a bank.
        FloatWithdrawal = "float_withdrawal",
        /// Over the instant network.
        InstantOut = "instant_out",
        /// To a payee who charges the account through a network.
        NetworkDebit = "network_debit",
        /// Into the currency that replaces another by law.
        CurrencyReplacement = "currency_replacement",
        /// Abroad.
        RemitOut = "remit_out",
        /// Of a bill.
        BillPayment = "bill_payment",
        /// Of airtime.
        AirtimePurchase = "airtime_purchase",
        /// Of a prepaid service.
        PrepaidPurchase = "prepaid_purchase",
        /// To a partner.
        PartnerPayment = "partner_payment",
        /// A container of payments.
        BulkPayment = "bulk_payment",
        /// Payout to a merchant.
        SettlementPayout = "settlement_payout",
        /// Back to a payer.
        Refund = "refund",
        /// Payout of a loan.
        LoanDisbursement = "loan_disbursement",
        /// From a linked account at a bank.
        BankTransferIn = "bank_transfer_in",
        /// Deposit of an agent.
        FloatTopup = "float_topup",
        /// From the instant network.
        InstantIn = "instant_in",
        /// From an account elsewhere that the payee charges.
        DebitCollect = "debit_collect",
        /// From abroad.
        RemitIn = "remit_in",
        /// To a merchant from another network.
        MerchantPaymentIn = "merchant_payment_in",
        /// From a card into a wallet.
        CardTopup = "card_topup",
        /// From a partner.
        PartnerPayout = "partner_payout",
        /// Back from a network.
        Return = "return",
        /// Back by decision of a card scheme.
        Chargeback = "chargeback",
        /// With a card in a shop.
        CardPayment = "card_payment",
        /// With a card at a cash machine.
        CardWithdrawal = "card_withdrawal",
        /// Approval of an online card payment.
        OnlineApproval = "online_approval",
        /// Fee.
        Fee = "fee",
        /// Interest.
        Interest = "interest",
        /// Allowance for loans.
        LoanProvision = "loan_provision",
        /// Commission.
        CommissionCredit = "commission_credit",
        /// Payout of commissions.
        CommissionPayout = "commission_payout",
        /// Gift of a promotion.
        PromotionCredit = "promotion_credit",
        /// Points for a payment.
        PointsEarn = "points_earn",
        /// To and from unclaimed money.
        DormancyTransfer = "dormancy_transfer",
        /// Of a debt to the institution.
        DebtRecovery = "debt_recovery",
        /// Test payment of the institution.
        Probe = "probe",
        /// Use of points.
        PointsRedeem = "points_redeem",
        /// Out of a group.
        GroupPayout = "group_payout",
        /// Out of a deposit.
        DepositClose = "deposit_close",
        /// Credit while a dispute is open.
        DisputeCredit = "dispute_credit",
        /// Return of that credit.
        DisputeCreditBack = "dispute_credit_back",
        /// Reversal by the staff.
        Reversal = "reversal",
        /// Adjustment by the staff.
        Adjustment = "adjustment",
        /// Loan to loss.
        LoanWriteoff = "loan_writeoff",
        /// Settlement with a network.
        NetworkSettlement = "network_settlement",
        /// Costs of a network.
        NetworkCost = "network_cost",
        /// Income of the institution.
        IncomeWithdrawal = "income_withdrawal",
    }
}

/// Which of the confirmations that a movement can have is meant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// The person who pays or takes confirms the movement.
    Order,
    /// The receiver of a `claim_transfer` claims it.
    Claim,
    /// The agent confirms a `cash_out` with the code of a customer.
    HandOver,
}

impl MovementType {
    /// The act by which a person confirms a movement of this type at this step; nothing where no
    /// person confirms it. A new type does not compile without its line here.
    #[must_use]
    pub const fn act(self, step: Step) -> Option<ActCode> {
        match step {
            Step::Order => self.order(),
            Step::Claim => match self {
                Self::ClaimTransfer => Some(ActCode::PaymentClaim),
                _ => None,
            },
            Step::HandOver => match self {
                Self::CashOut => Some(ActCode::CashHandOver),
                _ => None,
            },
        }
    }

    const fn order(self) -> Option<ActCode> {
        Some(match self {
            Self::P2pTransfer
            | Self::ClaimTransfer
            | Self::BankTransferOut
            | Self::AccountTransfer
            | Self::InstantOut
            | Self::RemitOut => ActCode::PaymentSend,
            Self::OwnTransfer | Self::FxConversion => ActCode::PaymentOwn,
            Self::MerchantPayment => ActCode::PaymentShop,
            Self::BillPayment | Self::PrepaidPurchase => ActCode::PaymentBill,
            Self::AirtimePurchase => ActCode::PaymentAirtime,
            Self::PartnerPayment => ActCode::PaymentPartner,
            Self::BankTransferIn | Self::FloatTopup => ActCode::PaymentIn,
            Self::Refund => ActCode::PaymentRefund,
            Self::CashIn => ActCode::CashIn,
            Self::CashOut => ActCode::CashOut,
            Self::FloatTransfer => ActCode::FloatSend,
            Self::FloatWithdrawal => ActCode::FloatWithdraw,
            Self::LoanRepayment | Self::LoanRecovery => ActCode::LoanRepay,
            Self::LoanCancellation => ActCode::LoanCancel,
            Self::SavingsContribution | Self::GroupContribution | Self::DepositOpen => {
                ActCode::SavingsPutIn
            }
            Self::SavingsWithdrawal | Self::GroupPayout | Self::DepositClose => {
                ActCode::SavingsTakeOut
            }
            Self::PointsRedeem => ActCode::PointsRedeem,
            Self::BulkPayment => ActCode::PaymentFile,
            Self::LoanDisbursement => ActCode::LoanAccept,
            Self::OnlineApproval => ActCode::CardOnline,
            Self::NetworkDebit
            | Self::CurrencyReplacement
            | Self::SettlementPayout
            | Self::InstantIn
            | Self::DebitCollect
            | Self::RemitIn
            | Self::MerchantPaymentIn
            | Self::CardTopup
            | Self::PartnerPayout
            | Self::Return
            | Self::Chargeback
            | Self::CardPayment
            | Self::CardWithdrawal
            | Self::Fee
            | Self::Interest
            | Self::LoanProvision
            | Self::CommissionCredit
            | Self::CommissionPayout
            | Self::PromotionCredit
            | Self::PointsEarn
            | Self::DormancyTransfer
            | Self::DebtRecovery
            | Self::Probe
            | Self::DisputeCredit
            | Self::DisputeCreditBack
            | Self::Reversal
            | Self::Adjustment
            | Self::LoanWriteoff
            | Self::NetworkSettlement
            | Self::NetworkCost
            | Self::IncomeWithdrawal => return None,
        })
    }
}
