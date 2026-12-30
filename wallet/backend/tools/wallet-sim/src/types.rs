// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Each type of the contract with the operations of its table in `connector-types.md`.

/// One type as the simulator plays it.
#[derive(Debug, Clone, Copy)]
pub struct TypeTable {
    /// Name of the type.
    pub name: &'static str,
    /// Its operations.
    pub operations: &'static [&'static str],
    /// The code with which its external system refuses.
    pub refusal: &'static str,
}

/// Every type.
#[rustfmt::skip]
pub const TYPES: &[TypeTable] = &[
    TypeTable { name: "core_banking", refusal: "AC04", operations: &["FindCustomer", "GetCustomer", "ListAccounts", "GetBalance", "ListEntries", "PlaceHold", "ReleaseHold", "CreateTransfer", "GetTransfer", "GetStatement", "OpenAccount"] },
    TypeTable { name: "wallet_provider", refusal: "AC04", operations: &["OpenWallet", "CloseWallet", "GetBalance", "ListEntries", "PlaceHold", "CaptureHold", "ReleaseHold", "Post", "Reverse", "GetPosting"] },
    TypeTable { name: "payment_network", refusal: "AC04", operations: &["ListParticipants", "ResolveAlias", "CheckPayee", "SendPayment", "GetPayment", "RequestReturn", "RequestPayment", "CollectDebit", "DeclineRequest"] },
    TypeTable { name: "card_processor", refusal: "AC04", operations: &["IssueCard", "ActivateCard", "SetCardState", "SetControls", "ReplaceCard", "StartPinChange", "StartDetailsView", "StartWalletProvisioning", "ListTokens", "RemoveToken", "AnswerOnlineApproval", "ListCardMovements", "RaiseDispute"] },
    TypeTable { name: "card_acceptance", refusal: "AC04", operations: &["StartPayment", "GetPayment", "RefundPayment"] },
    TypeTable { name: "identity_verification", refusal: "AC04", operations: &["StartCheck", "GetCheck"] },
    TypeTable { name: "registry", refusal: "AC04", operations: &["LookUpPerson", "LookUpBusiness", "LookUpReported", "EnterReported", "WithdrawReported"] },
    TypeTable { name: "credit_bureau", refusal: "AC04", operations: &["RequestReport", "SubmitRecords"] },
    TypeTable { name: "scoring", refusal: "AC04", operations: &["RequestDecision"] },
    TypeTable { name: "biller", refusal: "AC04", operations: &["ListBillers", "ListProducts", "ValidateReference", "GetBill", "PayBill", "GetPayment"] },
    TypeTable { name: "message_delivery", refusal: "AC04", operations: &["Send", "GetStatus"] },
    TypeTable { name: "screening", refusal: "AC04", operations: &["ScreenParty", "ScreenPayment", "GetListEntry"] },
    TypeTable { name: "fraud_monitoring", refusal: "AC04", operations: &["ScorePayment", "ReportEvent"] },
    TypeTable { name: "fx_rates", refusal: "AC04", operations: &["GetRates"] },
    TypeTable { name: "remittance", refusal: "AC04", operations: &["ListCorridors", "GetQuote", "SendRemittance", "GetRemittance", "CancelRemittance"] },
    TypeTable { name: "sim_status", refusal: "AC04", operations: &["GetSimStatus"] },
    TypeTable { name: "loan_provider", refusal: "AC04", operations: &["ListOffers", "CreateLoan", "GetLoan", "ListInstalments", "Repay", "ChangeLoan"] },
    TypeTable { name: "savings_provider", refusal: "AC04", operations: &["OpenDeposit", "GetDeposit", "ChangeDeposit", "CloseDeposit", "ListDeposits"] },
    TypeTable { name: "insurance", refusal: "AC04", operations: &["ListProducts", "GetQuote", "BuyPolicy", "GetPolicy", "ReportPremium", "ListPolicies", "FileClaim", "GetClaim", "CancelPolicy"] },
    TypeTable { name: "investments", refusal: "AC04", operations: &["ListHoldings", "ListTransactions"] },
    TypeTable { name: "support_desk", refusal: "AC04", operations: &["CreateTicket", "AddMessage", "CloseTicket"] },
    TypeTable { name: "general_ledger", refusal: "AC04", operations: &["DeliverDayExport", "GetDeliveryState"] },
    TypeTable { name: "report_delivery", refusal: "AC04", operations: &["SubmitReport", "GetReceipt"] },
    TypeTable { name: "file_scan", refusal: "AC04", operations: &["Scan"] },
    TypeTable { name: "assistant", refusal: "AC04", operations: &["Answer", "Summarise"] },
    TypeTable { name: "file_delivery", refusal: "AC04", operations: &["Deliver", "GetDelivery"] },
    TypeTable { name: "tax_documents", refusal: "AC04", operations: &["RegisterDocument", "GetDocumentState"] },
];
