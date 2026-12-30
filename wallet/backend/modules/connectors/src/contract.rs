// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the connector contract fixes for every connector: the operations that move money
//! (contract §10, mark **value**) and what each type must offer.

/// The operations with the mark **value**.
pub(crate) const VALUE: [&str; 10] = [
    "CreateTransfer",
    "CaptureHold",
    "Post",
    "Reverse",
    "SendPayment",
    "CollectDebit",
    "AnswerOnlineApproval",
    "RefundPayment",
    "PayBill",
    "SendRemittance",
];

/// The types that an institution cannot do without (contract §11).
pub(crate) const NEEDED: [&str; 3] = ["core_banking", "message_delivery", "screening"];

/// Each type with what it must offer; of the names joined by `|` one is enough. A name is an
/// operation, a callback or a kind of file, and `statement_only` is an operation that only a
/// statement proves. A type that is not listed is not known.
const MUST_OFFER: [(&str, &str); 27] = [
    ("core_banking", "GetStatement|account_statement"),
    (
        "wallet_provider",
        "OpenWallet CloseWallet GetBalance ListEntries PlaceHold CaptureHold ReleaseHold Post \
         Reverse GetPosting",
    ),
    (
        "payment_network",
        "SendPayment GetPayment|statement_only settlement_report|account_statement",
    ),
    (
        "card_processor",
        "IssueCard ActivateCard SetCardState SetControls ReplaceCard StartDetailsView",
    ),
    (
        "card_acceptance",
        "StartPayment GetPayment RefundPayment PaymentFinished",
    ),
    ("identity_verification", "StartCheck GetCheck"),
    ("registry", "LookUpPerson|LookUpBusiness|LookUpReported"),
    ("credit_bureau", "RequestReport"),
    ("scoring", "RequestDecision"),
    (
        "biller",
        "ListBillers ValidateReference PayBill GetPayment settlement_report",
    ),
    ("message_delivery", "Send"),
    ("screening", "ScreenParty ScreenPayment GetListEntry"),
    ("fraud_monitoring", "ScorePayment"),
    ("fx_rates", "GetRates"),
    (
        "remittance",
        "ListCorridors|RemittanceReceived GetQuote|RemittanceReceived \
         SendRemittance|RemittanceReceived GetRemittance|RemittanceReceived",
    ),
    ("sim_status", "GetSimStatus"),
    (
        "loan_provider",
        "ListOffers CreateLoan GetLoan ListInstalments Repay",
    ),
    (
        "savings_provider",
        "OpenDeposit GetDeposit CloseDeposit ListDeposits",
    ),
    (
        "insurance",
        "ListProducts GetQuote BuyPolicy GetPolicy ListPolicies CancelPolicy",
    ),
    ("investments", "ListHoldings"),
    (
        "support_desk",
        "CreateTicket AddMessage CloseTicket TicketUpdated",
    ),
    ("general_ledger", "DeliverDayExport GetDeliveryState"),
    ("report_delivery", "SubmitReport GetReceipt"),
    ("file_scan", "Scan"),
    ("assistant", "Answer Summarise"),
    ("file_delivery", "Deliver GetDelivery"),
    ("tax_documents", "RegisterDocument GetDocumentState"),
];

/// Whether a type is known and everything it must offer is among the names.
pub(crate) fn offers_all(kind: &str, offered: &[&str]) -> bool {
    let found = MUST_OFFER.iter().find(|(name, _)| *name == kind);
    found.is_some_and(|(_, needed)| {
        needed
            .split_whitespace()
            .all(|one| one.split('|').any(|name| offered.contains(&name)))
    })
}
